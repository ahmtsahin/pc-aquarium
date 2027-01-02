//! X11 üstünden masaüstü işleri: ekranların listesi, duvar kâğıdı penceresinin masaüstü katmanına
//! yerleştirilmesi, imlecin ve öteki pencerelerin yoklanması.
//!
//! Wayland oturumlarında da kullanılır: orada X11 programları XWayland üstünden çalışır ve
//! pencere yöneticileri onların "masaüstü" türündeki pencerelerini de masaüstü katmanına koyar.
//!
//! Buradaki bağlantı winit'inkinden ayrıdır; yalnızca sorgular ve birkaç pencere isteği içindir.

use crate::sys::screens::{Rect, Screen};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::OnceLock;
use x11rb::connection::Connection;
use x11rb::protocol::composite::ConnectionExt as _;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xproto::{AtomEnum, ConfigureWindowAux, ConnectionExt as _, ImageFormat, ImageOrder, MapState, PropMode, StackMode, Window};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_DESKTOP,
        _NET_WM_WINDOW_TYPE_DOCK,
        _NET_WM_STATE,
        _NET_WM_STATE_STICKY,
        _NET_WM_STATE_SKIP_TASKBAR,
        _NET_WM_STATE_SKIP_PAGER,
        _NET_WM_STATE_BELOW,
        _NET_WM_STATE_HIDDEN,
        _NET_WM_STATE_FULLSCREEN,
        _NET_WM_STATE_MAXIMIZED_VERT,
        _NET_WM_STATE_MAXIMIZED_HORZ,
        _NET_WM_DESKTOP,
        _NET_WM_WINDOW_OPACITY,
        _NET_CURRENT_DESKTOP,
        _NET_CLIENT_LIST_STACKING,
        _NET_ACTIVE_WINDOW,
        _NET_FRAME_EXTENTS,
        _GTK_FRAME_EXTENTS,
        _NET_WM_STRUT_PARTIAL,
        _NET_WM_STRUT,
        _NET_WORKAREA,
        _NET_SUPPORTING_WM_CHECK,
        _NET_SUPPORTED,
        _NET_WM_NAME,
        UTF8_STRING,
    }
}

struct Session {
    conn: RustConnection,
    root: Window,
    atoms: Atoms,
    /// Sunucu, bir Wayland oturumunun içinde çalışan XWayland mı?
    xwayland: bool,
    /// Sunucu ekranların listesini verebiliyor mu (RandR 1.5)?
    monitors: bool,
    /// Görüntülerde bir pikselin baytları en az anlamlısından mı başlıyor?
    lsb: bool,
    /// Kök pencerenin renk maskeleri (kırmızı, yeşil, mavi).
    masks: (u32, u32, u32),
}

fn open() -> Option<Session> {
    let (conn, screen) = RustConnection::connect(None).ok()?;
    let (root, lsb, masks) = {
        let setup = conn.setup();
        let s = setup.roots.get(screen)?;
        let masks = s.allowed_depths.iter().flat_map(|d| d.visuals.iter()).find(|v| v.visual_id == s.root_visual).map(|v| (v.red_mask, v.green_mask, v.blue_mask)).unwrap_or((0xFF0000, 0xFF00, 0xFF));
        (s.root, setup.image_byte_order == ImageOrder::LSB_FIRST, masks)
    };
    let atoms = Atoms::new(&conn).ok()?.reply().ok()?;
    let monitors = conn.randr_query_version(1, 5).ok().and_then(|c| c.reply().ok()).map(|v| (v.major_version, v.minor_version) >= (1, 5)).unwrap_or(false);
    // XWayland kendini bu adlı eklentiyle tanıtır.
    let xwayland = conn.query_extension(b"XWAYLAND").ok().and_then(|c| c.reply().ok()).is_some_and(|r| r.present);
    Some(Session { conn, root, atoms, xwayland, monitors, lsb, masks })
}

/// Bağlantı ilk gerektiğinde açılır ve uygulama boyunca açık kalır. X11 ekranı yoksa `None`.
fn session() -> Option<&'static Session> {
    static SESSION: OnceLock<Option<Session>> = OnceLock::new();
    SESSION.get_or_init(open).as_ref()
}

/// Bir X11 ekranına (ya da XWayland'e) bağlanılabiliyor mu?
pub fn available() -> bool {
    session().is_some()
}

impl Session {
    /// 32 bitlik değerlerden oluşan bir özellik (pencere listesi, atom listesi, sayı).
    fn values(&self, win: Window, property: u32) -> Vec<u32> {
        self.conn.get_property(false, win, property, AtomEnum::ANY, 0, 8192).ok().and_then(|c| c.reply().ok()).and_then(|r| r.value32().map(|v| v.collect())).unwrap_or_default()
    }

    fn text(&self, win: Window, property: u32) -> String {
        self.conn.get_property(false, win, property, AtomEnum::ANY, 0, 256).ok().and_then(|c| c.reply().ok()).map(|r| String::from_utf8_lossy(&r.value).into_owned()).unwrap_or_default()
    }

    fn is_desktop(&self, win: Window) -> bool {
        self.values(win, self.atoms._NET_WM_WINDOW_TYPE).contains(&self.atoms._NET_WM_WINDOW_TYPE_DESKTOP)
    }

    /// Pencerenin kendisi ya da (pencere yöneticisinin çerçevesiyse) içindeki pencere masaüstü türünde mi?
    fn holds_desktop(&self, win: Window, depth: u32) -> bool {
        if self.is_desktop(win) {
            return true;
        }
        if depth == 0 {
            return false;
        }
        let children = self.conn.query_tree(win).ok().and_then(|c| c.reply().ok()).map(|t| t.children).unwrap_or_default();
        children.into_iter().any(|c| self.holds_desktop(c, depth - 1))
    }

    /// Pencerenin kök pencerenin hemen altındaki atası (pencere yöneticisi çerçeve eklediyse o çerçeve).
    fn top_level(&self, win: Window) -> Window {
        let mut current = win;
        for _ in 0..16 {
            let Some(tree) = self.conn.query_tree(current).ok().and_then(|c| c.reply().ok()) else { break };
            if tree.parent == self.root || tree.parent == 0 {
                break;
            }
            current = tree.parent;
        }
        current
    }

    /// Pencerenin ekrandaki yeri: (x, y, genişlik, yükseklik).
    fn rect(&self, win: Window) -> Option<Rect> {
        let size = self.conn.get_geometry(win).ok()?;
        let origin = self.conn.translate_coordinates(win, self.root, 0, 0).ok()?;
        let (size, origin) = (size.reply().ok()?, origin.reply().ok()?);
        Some((origin.dst_x as i32, origin.dst_y as i32, size.width as i32, size.height as i32))
    }

    fn stack(&self, win: Window, mode: StackMode) {
        let _ = self.conn.configure_window(win, &ConfigureWindowAux::new().stack_mode(mode));
    }
}

/// Bağlı ekranlar (sırasız). X11 ekranı yoksa boş.
pub fn monitors() -> Vec<Screen> {
    let Some(s) = session() else { return Vec::new() };
    let mut out: Vec<Screen> = Vec::new();
    if s.monitors {
        if let Some(reply) = s.conn.randr_get_monitors(s.root, true).ok().and_then(|c| c.reply().ok()) {
            for m in reply.monitors {
                let screen = Screen { x: m.x as i32, y: m.y as i32, w: m.width as i32, h: m.height as i32, primary: m.primary };
                // Aynı görüntüyü gösteren (yansıtılan) ekranlar tek ekran sayılır.
                if screen.w > 0 && screen.h > 0 && !out.iter().any(|o| o.rect() == screen.rect()) {
                    out.push(screen);
                }
            }
        }
    }
    if out.is_empty() {
        // Liste alınamıyorsa kök pencerenin tamamı tek ekrandır.
        if let Some(g) = s.conn.get_geometry(s.root).ok().and_then(|c| c.reply().ok()) {
            out.push(Screen { x: 0, y: 0, w: g.width as i32, h: g.height as i32, primary: true });
        }
    }
    out
}

/// Pencere yöneticisinin adı (tanılama için); yoksa boş.
pub fn window_manager() -> String {
    let Some(s) = session() else { return String::new() };
    match s.values(s.root, s.atoms._NET_SUPPORTING_WM_CHECK).first() {
        Some(owner) => s.text(*owner, s.atoms._NET_WM_NAME),
        None => String::new(),
    }
}

/// X11 sunucusu, bir Wayland oturumunun içindeki XWayland mı?
pub fn is_xwayland() -> bool {
    session().is_some_and(|s| s.xwayland)
}

/// Pencere yöneticisi "masaüstü" türündeki pencereleri tanıyor mu? Tanımıyorsa (ya da hiç pencere
/// yöneticisi yoksa) pencere onun yönetimine bırakılmadan en alta yerleştirilir.
pub fn manages_desktop_windows() -> bool {
    let Some(s) = session() else { return false };
    s.values(s.root, s.atoms._NET_SUPPORTED).contains(&s.atoms._NET_WM_WINDOW_TYPE_DESKTOP)
}

/// Akvaryum penceresinin en üst düzeydeki atası (bkz. `Session::top_level`).
static OWN_TOP: AtomicU32 = AtomicU32::new(0);
/// Pencerenin yeri yeniden istenebilecek kalan deneme sayısı (pencere yöneticisi kabul etmiyorsa ısrar edilmez).
static PLACE_TRIES: AtomicU32 = AtomicU32::new(0);

/// Pencere görünmeden önce: her çalışma alanında dursun, görev çubuğunda ve pencere listesinde
/// yer almasın. (Pencereyi görünür yapmak winit'in işidir: kendi tuttuğu durumla uyuşmayan bir
/// pencereyi yeniden gizler.)
pub fn prepare_desktop_window(win: Window) -> Result<(), String> {
    let s = session().ok_or_else(|| crate::sys::tr("X11 ekranına bağlanılamadı.", "Could not connect to the X11 display.").to_string())?;
    let a = &s.atoms;
    let run = || -> Result<(), x11rb::errors::ConnectionError> {
        s.conn.change_property32(PropMode::REPLACE, win, a._NET_WM_STATE, AtomEnum::ATOM, &[a._NET_WM_STATE_STICKY, a._NET_WM_STATE_SKIP_TASKBAR, a._NET_WM_STATE_SKIP_PAGER, a._NET_WM_STATE_BELOW])?;
        s.conn.change_property32(PropMode::REPLACE, win, a._NET_WM_DESKTOP, AtomEnum::CARDINAL, &[0xFFFF_FFFF])?;
        s.conn.flush()
    };
    run().map_err(|e| text2!("Pencere masaüstüne yerleştirilemedi: {}", "Could not place the window on the desktop: {}", e))
}

/// Görünür yapılan pencereyi yerine ve sırasına koyar. `below`: masaüstü katmanındaki öteki
/// pencerelerin (masaüstü ortamının simge penceresi) altına mı, üstüne mi?
pub fn place_desktop_window(win: Window, rect: Rect, below: bool) {
    let Some(s) = session() else { return };
    // Pencereyi görünür yapma isteği başka bir bağlantıdan (winit'inkinden) gitti ve pencere
    // yöneticisi onu kendi sırasıyla işler: görünene kadar kısa bir süre beklenir.
    for _ in 0..40 {
        let shown = s.conn.get_window_attributes(win).ok().and_then(|c| c.reply().ok()).is_some_and(|a| a.map_state == MapState::VIEWABLE);
        if shown {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let _ = s.conn.configure_window(win, &ConfigureWindowAux::new().x(rect.0).y(rect.1).width(rect.2.max(1) as u32).height(rect.3.max(1) as u32));
    if below {
        s.stack(win, StackMode::BELOW);
    }
    let _ = s.conn.flush();
    OWN_TOP.store(0, Ordering::Relaxed);
    PLACE_TRIES.store(6, Ordering::Relaxed);
}

/// Saniyede bir çağrılır: pencere, masaüstü katmanındaki yerini ve sırasını korur.
pub fn tend_desktop_window(win: Window, rect: Rect, below: bool, managed: bool) {
    let Some(s) = session() else { return };
    // Yanıtı beklenmeyen isteklerin hataları (o sırada kapanmış bir pencere) birikmesin.
    while let Ok(Some(_)) = s.conn.poll_for_event() {}
    OWN_TOP.store(s.top_level(win), Ordering::Relaxed);
    if managed {
        let list = s.values(s.root, s.atoms._NET_CLIENT_LIST_STACKING);
        if let Some(at) = list.iter().position(|w| *w == win) {
            // Liste alttan üste sıralıdır. Masaüstü ortamı kendi masaüstü penceresini yeniden açarsa
            // (oturum açılırken, kabuk yeniden başlayınca) sıra bozulur.
            if below && list[..at].iter().any(|w| s.is_desktop(*w)) {
                s.stack(win, StackMode::BELOW);
            } else if !below && list[at + 1..].iter().any(|w| s.is_desktop(*w)) {
                s.stack(win, StackMode::ABOVE);
            }
        }
    } else {
        // Yönetilmeyen pencere: yeni açılan pencerelerin de altında kalmalı.
        let siblings = s.conn.query_tree(s.root).ok().and_then(|c| c.reply().ok()).map(|t| t.children).unwrap_or_default();
        if siblings.first() != Some(&win) {
            s.stack(win, StackMode::BELOW);
        }
    }
    if s.rect(win).is_some_and(|now| now != rect) && PLACE_TRIES.load(Ordering::Relaxed) > 0 {
        PLACE_TRIES.fetch_sub(1, Ordering::Relaxed);
        let _ = s.conn.configure_window(win, &ConfigureWindowAux::new().x(rect.0).y(rect.1).width(rect.2.max(1) as u32).height(rect.3.max(1) as u32));
    }
    let _ = s.conn.flush();
}

/// Ekranı kaplıyor olabilecek pencereler: tam ekran ya da büyütülmüş olanlar ve öndeki pencere.
/// Her birinin yeri (sol, üst, sağ, alt) ve tam ekran ya da büyütülmüş olup olmadığı verilir. Simge
/// durumundakiler, başka çalışma alanındakiler, paneller ve masaüstü pencereleri sayılmaz.
pub fn covering_windows(own: Window) -> Vec<((i32, i32, i32, i32), bool)> {
    let Some(s) = session() else { return Vec::new() };
    let a = &s.atoms;
    let current = s.values(s.root, a._NET_CURRENT_DESKTOP).first().copied();
    let active = s.values(s.root, a._NET_ACTIVE_WINDOW).first().copied();
    let mut out = Vec::new();
    for win in s.values(s.root, a._NET_CLIENT_LIST_STACKING) {
        if win == own {
            continue;
        }
        let state = s.values(win, a._NET_WM_STATE);
        let has = |atom: u32| state.contains(&atom);
        let filling = has(a._NET_WM_STATE_FULLSCREEN) || (has(a._NET_WM_STATE_MAXIMIZED_VERT) && has(a._NET_WM_STATE_MAXIMIZED_HORZ));
        if has(a._NET_WM_STATE_HIDDEN) || !(filling || Some(win) == active) {
            continue;
        }
        let kind = s.values(win, a._NET_WM_WINDOW_TYPE);
        if kind.contains(&a._NET_WM_WINDOW_TYPE_DESKTOP) || kind.contains(&a._NET_WM_WINDOW_TYPE_DOCK) {
            continue;
        }
        if let (Some(current), Some(on)) = (current, s.values(win, a._NET_WM_DESKTOP).first().copied()) {
            if on != current && on != 0xFFFF_FFFF {
                continue;
            }
        }
        let Some((x, y, w, h)) = s.rect(win) else { continue };
        // Çerçevenin kalınlıkları: sol, sağ, üst, alt. Çerçevesini kendi çizen programların
        // (Chrome, GTK) penceresinde gölgeye ayrılmış, görünmeyen bir pay da vardır: o çıkarılır.
        let (frame, shadow) = (s.values(win, a._NET_FRAME_EXTENTS), s.values(win, a._GTK_FRAME_EXTENTS));
        let thick = |sides: &[u32], i: usize| sides.get(i).copied().unwrap_or(0).min(512) as i32;
        let edge = |i: usize| thick(&frame, i) - thick(&shadow, i);
        out.push(((x - edge(0), y - edge(2), x + w + edge(1), y + h + edge(3)), filling));
    }
    out
}

/// Bir ekranın panellerden kalan yeri (sol, üst, sağ, alt). Paneller ayırttıkları yeri kendi
/// pencerelerinde bildirir; kendini gizleyen panel yer ayırtmaz.
pub fn free_area(screen: Rect) -> (i32, i32, i32, i32) {
    let mut free = (screen.0, screen.1, screen.0 + screen.2, screen.1 + screen.3);
    let Some(s) = session() else { return free };
    let a = &s.atoms;
    let Some((_, _, width, height)) = s.rect(s.root) else { return free };
    // Soruların hepsi birden gönderilir, yanıtlar sonra okunur: pencere başına beklenmez.
    let ask = |win: Window, property: u32| s.conn.get_property(false, win, property, AtomEnum::ANY, 0, 12).ok();
    let asked: Vec<_> = s.values(s.root, a._NET_CLIENT_LIST_STACKING).into_iter().map(|w| (w, ask(w, a._NET_WM_STRUT_PARTIAL), ask(w, a._NET_WM_STRUT))).collect();
    for (win, partial, full) in asked {
        let [partial, full] = [partial, full].map(|c| c.and_then(|c| c.reply().ok()).and_then(|r| r.value32().map(|v| v.collect::<Vec<u32>>())).unwrap_or_default());
        let strut = if partial.len() < 4 { full } else { partial };
        let Some(&[left, right, top, bottom]) = strut.get(..4) else { continue };
        // Panel yalnızca üstünde durduğu ekranda yer kaplar.
        if left | right | top | bottom != 0 && s.rect(win).is_some_and(|at| overlap(at, screen)) {
            free = reserve(free, [left, right, top, bottom].map(|v| v.min(65535) as i32), (width, height));
        }
    }
    // GNOME, üst çubuğunu kendisi çizer: onun penceresi yoktur, kalan yer yalnızca kök pencerede yazar.
    // Bu ölçü bütün ekranlar için tektir, o yüzden tek ekran varken kullanılır.
    if (screen.2, screen.3) == (width, height) {
        let desktop = s.values(s.root, a._NET_CURRENT_DESKTOP).first().copied().unwrap_or(0) as usize;
        if let Some(&[x, y, w, h]) = s.values(s.root, a._NET_WORKAREA).get(desktop * 4..desktop * 4 + 4) {
            free = within(free, (x as i32, y as i32, w as i32, h as i32));
        }
    }
    free
}

/// Boş yerin, pencere yöneticisinin bildirdiği çalışma alanı (x, y, genişlik, yükseklik) içinde kalan
/// kısmı. Alan verilmemişse ya da ekranın yarısından azını bırakıyorsa ölçü yok sayılır.
fn within(free: (i32, i32, i32, i32), area: Rect) -> (i32, i32, i32, i32) {
    let cut = (free.0.max(area.0), free.1.max(area.1), free.2.min(area.0 + area.2), free.3.min(area.1 + area.3));
    if (cut.2 - cut.0) * 2 >= free.2 - free.0 && (cut.3 - cut.1) * 2 >= free.3 - free.1 {
        cut
    } else {
        free
    }
}

/// Bir panelin ayırttığı yeri boş yerden çıkarır. Ölçüler (sol, sağ, üst, alt) ekranın değil, bütün
/// ekranları içine alan kök pencerenin kenarlarından başlar.
fn reserve(free: (i32, i32, i32, i32), strut: [i32; 4], root: (i32, i32)) -> (i32, i32, i32, i32) {
    let [left, right, top, bottom] = strut;
    (free.0.max(left), free.1.max(top), free.2.min(root.0 - right), free.3.min(root.1 - bottom))
}

/// Pencere yöneticisi ekranı şu an kendisi mi birleştiriyor (compositing)? Birleştirirken bütün üst
/// düzey pencereler ekran dışındaki birer resme yönlendirilmiştir; böyle bir resmi olmayan
/// pencereninkini sunucu vermez. (Birleştiricinin sahip olduğu `_NET_WM_CM_Sn` seçimi de bunu
/// söyler ama geç: KWin onu birleştirme durduktan birkaç saniye sonra bırakır.)
pub fn composited(win: Window) -> bool {
    let Some(s) = session() else { return false };
    let Ok(picture) = s.conn.generate_id() else { return false };
    let named = s.conn.composite_name_window_pixmap(s.top_level(win), picture).ok().is_some_and(|c| c.check().is_ok());
    if named {
        let _ = s.conn.free_pixmap(picture);
    }
    named
}

/// KDE Plasma'nın masaüstü pencereleri: her ekranınki ayrıdır. Simgeler de duvar kâğıdı da bu
/// pencerenin içindedir.
fn plasma_desktops(s: &Session) -> Vec<Window> {
    let class = u32::from(AtomEnum::WM_CLASS);
    s.values(s.root, s.atoms._NET_CLIENT_LIST_STACKING).into_iter().filter(|w| s.is_desktop(*w) && s.text(*w, class).contains("plasmashell")).collect()
}

fn overlap(a: Rect, b: Rect) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

/// Altındaki akvaryum görünsün diye Plasma'nın masaüstü pencerelerine verilen opaklık: %99.
///
/// KWin, masaüstü türündeki pencereleri saydam yerleri olsa da opak sayar ("masaüstünün altında
/// pencere olmaz") ve o yerleri siyah gösterir. Opaklığı %100'ün altında olan bir pencereyi ise
/// türüne bakmadan altındakilerle karıştırır ve o zaman saydam yerlerden alttaki pencere görünür.
/// Simgeler bundan etkilenmiş gibi durmaz: %1'lik fark göze görünmez.
///
/// Değer tam yüzde olmalıdır. KWin, pencere etkinleştiğinde ve etkinliğini yitirdiğinde opaklığı
/// tam yüzdeye yuvarlar: %99,9 ilk odak değişiminde %100 olur ve masaüstü kararırdı.
const SEE_THROUGH: u32 = (u32::MAX as u64 * 99 / 100) as u32;

/// Plasma'nın `over` ile kesişen masaüstü pencereleri altlarını göstersin (`Some`), ya da hepsi
/// eski hâline dönsün (`None`). Plasma yeniden başlarsa pencereleri yenilenir; KWin de bu değeri
/// yalnızca ekranı birleştirirken okur: akvaryum masaüstünün altındayken düzenli olarak yinelenir.
pub fn see_through(over: Option<Rect>) {
    let Some(s) = session() else { return };
    for win in plasma_desktops(s) {
        match over {
            Some(rect) => {
                if s.rect(win).is_some_and(|r| overlap(r, rect)) {
                    let _ = s.conn.change_property32(PropMode::REPLACE, win, s.atoms._NET_WM_WINDOW_OPACITY, AtomEnum::CARDINAL, &[SEE_THROUGH]);
                }
            }
            None => {
                let _ = s.conn.delete_property(win, s.atoms._NET_WM_WINDOW_OPACITY);
            }
        }
    }
    let _ = s.conn.flush();
}

/// 32 bitlik piksellerden (alfa, kırmızı, yeşil, mavi) kaçı tümüyle saydam? `lsb`: baytlar en
/// az anlamlısından mı başlıyor?
fn clear_pixels(data: &[u8], lsb: bool) -> usize {
    data.chunks_exact(4).filter(|p| p[if lsb { 3 } else { 0 }] == 0).count()
}

/// Plasma'nın `rect` ile kesişen masaüstü pencerelerinin ne kadarı saydam (0..1)? Birden çoksa en
/// az saydam olanınki verilir. Duvar kâğıdı bir resim ya da düz renkse 0'dır; bizim duvar kâğıdı
/// türümüz açıkken simgelerin ve araçların dışında kalan her yerdir. Pencere yoksa ya da içeriği
/// alınamıyorsa `None`.
pub fn plasma_clear_share(rect: Rect) -> Option<f32> {
    /// Pencerenin bu kadar satırına bakılır: 1920x1080 bir ekranda 70 KB.
    const ROWS: i32 = 9;
    let s = session()?;
    let mut least: Option<f32> = None;
    for win in plasma_desktops(s) {
        let Some(place) = s.rect(win).filter(|r| overlap(*r, rect)) else { continue };
        let depth = s.conn.get_geometry(win).ok()?.reply().ok()?.depth;
        let share = if depth != 32 {
            // Saydamlığı olmayan bir pencere altını gösteremez.
            0.0
        } else {
            let rows: Vec<_> = (0..ROWS).filter_map(|i| s.conn.get_image(ImageFormat::Z_PIXMAP, win, 0, (place.3 * (2 * i + 1) / (2 * ROWS)) as i16, place.2 as u16, 1, !0).ok()).collect();
            let (mut clear, mut all) = (0, 0);
            for row in rows {
                let data = row.reply().ok()?.data;
                clear += clear_pixels(&data, s.lsb);
                all += data.len() / 4;
            }
            clear as f32 / all.max(1) as f32
        };
        least = Some(least.map_or(share, |l| l.min(share)));
    }
    least
}

/// İmlecin altında ne var?
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Over {
    /// Akvaryum penceresi: fare olaylarını pencere kendisi alır.
    Own,
    /// Başka bir masaüstü penceresi (akvaryumun üstündeki saydam simge katmanı).
    Desktop,
    Elsewhere,
}

pub struct Pointer {
    /// Ekran koordinatı.
    pub x: i32,
    pub y: i32,
    /// Basılı fare tuşları: 1 sol, 2 orta, 4 sağ.
    pub buttons: u8,
    pub over: Over,
}

/// Son bakılan pencere ve masaüstü penceresi olup olmadığı: imleç aynı pencerenin üstünde
/// durdukça yeniden sorulmaz.
static LAST_UNDER: AtomicU32 = AtomicU32::new(0);
static LAST_UNDER_DESKTOP: AtomicU32 = AtomicU32::new(0);

pub fn pointer(own: Window) -> Option<Pointer> {
    let s = session()?;
    let p = s.conn.query_pointer(s.root).ok()?.reply().ok()?;
    if !p.same_screen {
        return None;
    }
    let mut top = OWN_TOP.load(Ordering::Relaxed);
    if top == 0 {
        top = s.top_level(own);
        OWN_TOP.store(top, Ordering::Relaxed);
    }
    let over = if p.child == 0 {
        Over::Elsewhere
    } else if p.child == top || p.child == own {
        Over::Own
    } else {
        if LAST_UNDER.swap(p.child, Ordering::Relaxed) != p.child {
            LAST_UNDER_DESKTOP.store(s.holds_desktop(p.child, 2) as u32, Ordering::Relaxed);
        }
        if LAST_UNDER_DESKTOP.load(Ordering::Relaxed) != 0 {
            Over::Desktop
        } else {
            Over::Elsewhere
        }
    };
    let mask = u16::from(p.mask);
    Some(Pointer { x: p.root_x as i32, y: p.root_y as i32, buttons: ((mask >> 8) & 7) as u8, over })
}

/// Ekranın bir bölgesinin o anki görüntüsü (RGBA). Öz sınama içindir: çizdiğimiz kare gerçekten
/// masaüstünde görünüyor mu? Görüntü süreçten dışarı çıkmaz.
pub fn capture(region: Rect) -> Option<(u32, u32, Vec<u8>)> {
    let s = session()?;
    let root = s.conn.get_geometry(s.root).ok()?.reply().ok()?;
    // Kök pencerenin dışına taşan bölüm alınamaz.
    let (x0, y0) = (region.0.max(0), region.1.max(0));
    let (x1, y1) = ((region.0 + region.2).min(root.width as i32), (region.1 + region.3).min(root.height as i32));
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let (w, h) = ((x1 - x0) as u32, (y1 - y0) as u32);
    let image = s.conn.get_image(ImageFormat::Z_PIXMAP, s.root, x0 as i16, y0 as i16, w as u16, h as u16, !0).ok()?.reply().ok()?;
    // Yalnızca bugünün olağan düzeni: piksel başına dört bayt.
    if !matches!(image.depth, 24 | 32) || image.data.len() < (w * h * 4) as usize {
        return None;
    }
    let shift = |mask: u32| mask.trailing_zeros().min(24);
    let (red, green, blue) = (shift(s.masks.0), shift(s.masks.1), shift(s.masks.2));
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for px in image.data.chunks_exact(4).take((w * h) as usize) {
        let bytes = [px[0], px[1], px[2], px[3]];
        let v = if s.lsb { u32::from_le_bytes(bytes) } else { u32::from_be_bytes(bytes) };
        rgba.extend_from_slice(&[(v >> red) as u8, (v >> green) as u8, (v >> blue) as u8, 255]);
    }
    Some((w, h, rgba))
}

/// Pencerenin yeri ve masaüstü pencereleri arasındaki sırası (tanılama için).
pub fn describe(win: Window) -> String {
    let Some(s) = session() else { return String::new() };
    let place = s.rect(win).map(|r| format!("{},{} {}x{}", r.0, r.1, r.2, r.3)).unwrap_or_default();
    let manager = window_manager();
    let list = s.values(s.root, s.atoms._NET_CLIENT_LIST_STACKING);
    let order = match list.iter().position(|w| *w == win) {
        Some(at) => format!(" | {}/{}", at + 1, list.len()),
        None => String::new(),
    };
    format!("X11 0x{win:x} [{place}] | {}{order}", if manager.is_empty() { "-" } else { manager.as_str() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_see_through_opacity_survives_rounding_to_whole_percents() {
        // KWin'in hesabı: yüzde = yuvarla(değer / 0xffffffff * 100).
        let opacity = SEE_THROUGH as f64 / u32::MAX as f64;
        assert_eq!((opacity * 100.0).round(), 99.0);
        assert!(((opacity * 100.0).round() / 100.0 - opacity).abs() < 1e-6);
    }

    #[test]
    fn only_fully_transparent_pixels_count_as_clear() {
        // Mavi, yeşil, kırmızı, alfa (en az anlamlı bayt önce): saydam, yarı saydam gölge, opak
        // siyah, renk baytları dolu ama yine saydam.
        let row = [0, 0, 0, 0, 0, 0, 0, 120, 0, 0, 0, 255, 9, 9, 9, 0];
        assert_eq!(clear_pixels(&row, true), 2);
        // Alfa, kırmızı, yeşil, mavi (en anlamlı bayt önce).
        let row = [0, 0, 0, 0, 120, 0, 0, 0, 255, 0, 0, 0];
        assert_eq!(clear_pixels(&row, false), 1);
        assert_eq!(clear_pixels(&[], true), 0);
    }

    #[test]
    fn panels_take_their_place_from_the_free_area() {
        let (one, root) = ((0, 0, 1920, 1080), (1920, 1080));
        assert_eq!(reserve(one, [0, 0, 38, 0], root), (0, 38, 1920, 1080));
        assert_eq!(reserve(reserve(one, [0, 0, 38, 0], root), [64, 0, 0, 44], root), (64, 38, 1920, 1036));
        assert_eq!(reserve(one, [0, 0, 0, 0], root), one);
        // Sağda daha yüksek bir ekran: soldakinin alt paneli, ölçüsünü kökün alt kenarından verir.
        assert_eq!(reserve(one, [0, 0, 0, 360 + 44], (4480, 1440)), (0, 0, 1920, 1036));
        // Sağdaki ekranın sol kenarındaki panel.
        assert_eq!(reserve((1920, 0, 4480, 1440), [1920 + 64, 0, 0, 0], (4480, 1440)), (1984, 0, 4480, 1440));
    }

    #[test]
    fn a_reported_work_area_only_counts_when_it_makes_sense() {
        let one = (0, 0, 1920, 1080);
        // GNOME'un üst çubuğu; panelin zaten çıkarıldığı yer.
        assert_eq!(within(one, (0, 32, 1920, 1048)), (0, 32, 1920, 1080));
        assert_eq!(within((0, 38, 1920, 1080), (0, 38, 1920, 1042)), (0, 38, 1920, 1080));
        // Boş, ters ya da ekranı neredeyse yok sayan ölçüler.
        for wrong in [(0, 0, 0, 0), (0, 0, 300, 200), (3000, 0, 1920, 1080), (0, 0, -1, -1)] {
            assert_eq!(within(one, wrong), one, "{wrong:?}");
        }
    }

    #[test]
    fn desktops_beside_the_aquarium_are_left_alone() {
        let (left, right) = ((0, 0, 1920, 1080), (1920, 0, 2560, 1440));
        assert!(overlap(left, left) && overlap(left, (0, 0, 4480, 1440)) && overlap(right, (0, 0, 4480, 1440)));
        assert!(!overlap(left, right) && !overlap(right, left));
        assert!(!overlap(left, (0, 1080, 1920, 1080)));
        assert!(overlap((-1280, -200, 1280, 1024), (-1, 0, 2, 2)));
    }
}
