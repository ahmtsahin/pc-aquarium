//! Duvar kâğıdı modu: pencereyi masaüstü simgelerinin arkasına yerleştirir.
//!
//! Windows'un masaüstü, "Progman" penceresi ve onun katmanlarından oluşur. Progman'a 0x052C
//! iletisi gönderilince simgelerin arkasında boş bir "WorkerW" katmanı açılır; canlı duvar
//! kâğıtları oraya yerleşir. Katmanların dizilişi Windows sürümüne göre değişir:
//!
//! * Eski düzen: simgeler üst düzey bir WorkerW'nin içindedir, arkasında ikinci bir üst düzey
//!   WorkerW durur. Pencere bu ikincisinin çocuğu yapılır.
//! * Yeni düzen (Windows 11 24H2 ve sonrası): simgeler de WorkerW de Progman'ın çocuğudur.
//!   Pencere ya o WorkerW'nin içine konur ya da Progman'ın çocuğu yapılıp simgelerin hemen
//!   altına dizilir.
//!
//! On macOS, places the window at `kCGDesktopWindowLevel` (above the system wallpaper
//! and below desktop icons).
//!
//! Linux'ta pencere "masaüstü" türünde bir X11 penceresidir (Wayland oturumlarında XWayland
//! üstünden): pencere yöneticileri bu türü bütün pencerelerin altındaki masaüstü katmanına koyar.
//! Simgelerin nerede durduğu masaüstü ortamına göre değişir, yerleşim de ona göre seçilir:
//!
//! * Simgeler ayrı ve saydam bir pencerededir (GNOME, Cinnamon, Budgie): akvaryum onun altına
//!   yerleşir, simgeler üstünde görünür.
//! * Simgeleri çizen pencere duvar kâğıdını da kendisi çizer (Xfce, MATE, LXQt): akvaryum onun
//!   üstüne gelir ve simgeleri örter.
//! * KDE Plasma da öyledir, ama duvar kâğıdını eklentilere çizdirir: hiçbir şey çizmeyen bir
//!   eklentiyle Plasma'nın masaüstü saydamlaşır, akvaryum onun altına yerleşir ve simgelerin
//!   arkasında görünür (bkz. `linux::plasma`). Olmazsa akvaryum orada da üstte kalır.
//! * Pencere yöneticisi masaüstü türünü tanımıyorsa (i3, dwm) pencere onun yönetimine bırakılmaz,
//!   bütün pencerelerin en altına konur.

#[cfg(windows)]
use std::ffi::c_void;
#[cfg(windows)]
use std::ptr::{null, null_mut};
#[cfg(windows)]
use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, RECT};
#[cfg(windows)]
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
#[cfg(windows)]
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, GetMonitorInfoW, MonitorFromPoint, RedrawWindow, ReleaseDC, ScreenToClient, SelectObject, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, RDW_ALLCHILDREN, RDW_ERASE, RDW_INVALIDATE, RDW_UPDATENOW,
};
#[cfg(windows)]
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn PrintWindow(hwnd: HWND, hdc: *mut c_void, flags: u32) -> BOOL;
}

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

#[cfg(windows)]
pub fn class_of(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Strategy {
    /// Simgelerin arkasındaki WorkerW katmanının içine yerleş.
    WorkerW,
    /// Progman'ın çocuğu ol, simgelerin hemen altına dizil (katmanlı pencere olarak).
    Progman,
    /// Linux: masaüstü katmanında, oradaki öteki pencerelerin (simgelerin) üstünde.
    #[cfg(target_os = "linux")]
    Above,
    /// Linux: masaüstü katmanında, saydam simge penceresinin altında.
    #[cfg(target_os = "linux")]
    Below,
    /// Linux: pencere yöneticisine bırakılmadan, bütün pencerelerin en altında.
    #[cfg(target_os = "linux")]
    Bottom,
    /// Linux, KDE Plasma: Plasma'nın saydamlaştırılan masaüstünün altında; simgeler üstte görünür.
    /// Masaüstü saydamlaşana dek (ve saydamlaşamazsa) pencere `Above` gibi üsttedir.
    #[cfg(target_os = "linux")]
    Plasma,
}

#[cfg(windows)]
pub struct Desktop {
    pub progman: HWND,
    /// Simgelerin bulunduğu pencere.
    pub def_view: HWND,
    /// Simgelerin arkasındaki katman.
    pub workerw: HWND,
    /// Yeni düzen: katmanlar Progman'ın çocuğu.
    pub nested: bool,
}

#[cfg(windows)]
struct Search {
    def_view: HWND,
    workerw: HWND,
}

#[cfg(windows)]
unsafe extern "system" fn enum_top(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let found = &mut *(lparam as *mut Search);
    let view = FindWindowExW(hwnd, null_mut(), wide("SHELLDLL_DefView").as_ptr(), null());
    if !view.is_null() {
        found.def_view = view;
        // Simgeleri taşıyan pencereden sonraki WorkerW, simgelerin arkasındaki katmandır.
        found.workerw = FindWindowExW(null_mut(), hwnd, wide("WorkerW").as_ptr(), null());
    }
    1
}

#[cfg(windows)]
pub fn find_desktop() -> Option<Desktop> {
    unsafe {
        let progman = FindWindowW(wide("Progman").as_ptr(), null());
        if progman.is_null() {
            return None;
        }
        // Simgelerin arkasındaki katmanı açtır. Katman zaten varsa hiçbir şey olmaz.
        let mut result = 0usize;
        SendMessageTimeoutW(progman, 0x052C, 0xD, 0x1, SMTO_NORMAL, 1000, &mut result);
        SendMessageTimeoutW(progman, 0x052C, 0, 0, SMTO_NORMAL, 1000, &mut result);

        let view = FindWindowExW(progman, null_mut(), wide("SHELLDLL_DefView").as_ptr(), null());
        let worker = FindWindowExW(progman, null_mut(), wide("WorkerW").as_ptr(), null());
        if !view.is_null() && !worker.is_null() {
            return Some(Desktop { progman, def_view: view, workerw: worker, nested: true });
        }
        let mut found = Search { def_view: null_mut(), workerw: null_mut() };
        EnumWindows(Some(enum_top), &mut found as *mut Search as LPARAM);
        if found.def_view.is_null() {
            found.def_view = view;
        }
        Some(Desktop { progman, def_view: found.def_view, workerw: found.workerw, nested: false })
    }
}

pub struct Attached {
    pub strategy: Strategy,
    pub nested: bool,
}

/// Pencereyi masaüstünün arkasına yerleştirir. `rect`: ekran koordinatlarında (x, y, genişlik, yükseklik).
#[cfg(windows)]
pub fn attach(handle: isize, rect: (i32, i32, i32, i32), prefer: Option<Strategy>) -> Result<Attached, String> {
    let hwnd = handle as HWND;
    let d = find_desktop().ok_or_else(|| super::tr("Masaüstü penceresi bulunamadı.", "Could not find the desktop window.").to_string())?;
    let mut strategy = prefer.unwrap_or(Strategy::WorkerW);
    if d.workerw.is_null() {
        strategy = Strategy::Progman;
    }
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        SetWindowLongPtrW(hwnd, GWL_STYLE, (style & !(WS_POPUP as isize) & !(WS_CAPTION as isize) & !(WS_THICKFRAME as isize)) | WS_CHILD as isize);
        let parent = match strategy {
            Strategy::WorkerW => {
                SetParent(hwnd, d.workerw);
                d.workerw
            }
            Strategy::Progman => {
                let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_LAYERED as isize);
                SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
                SetParent(hwnd, d.progman);
                d.progman
            }
        };
        if GetParent(hwnd) != parent {
            return Err(super::tr("Pencere masaüstüne bağlanamadı.", "Could not attach the window to the desktop.").to_string());
        }
        let mut origin = POINT { x: rect.0, y: rect.1 };
        ScreenToClient(parent, &mut origin);
        if strategy == Strategy::Progman && !d.def_view.is_null() {
            // Sıra: simgeler (üstte) → akvaryum → duran duvar kâğıdı (altta).
            SetWindowPos(hwnd, d.def_view, origin.x, origin.y, rect.2, rect.3, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            if !d.workerw.is_null() {
                SetWindowPos(d.workerw, hwnd, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        } else {
            SetWindowPos(hwnd, null_mut(), origin.x, origin.y, rect.2, rect.3, SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
        Ok(Attached { strategy, nested: d.nested })
    }
}

#[cfg(target_os = "macos")]
pub fn attach(handle: isize, rect: (i32, i32, i32, i32), _prefer: Option<Strategy>) -> Result<Attached, String> {
    let wid = unsafe { super::macos_ffi::pa_attach_wallpaper(handle as *mut std::ffi::c_void, rect.0, rect.1, rect.2, rect.3) };
    if wid == 0 {
        return Err(super::tr("Pencere masaüstüne yerleştirilemedi.", "Could not place the window on the desktop.").to_string());
    }
    Ok(Attached { strategy: Strategy::WorkerW, nested: false })
}

/// Linux'ta yerleştirilmiş duvar kâğıdı penceresi.
#[cfg(target_os = "linux")]
#[derive(Clone, Copy)]
struct Placed {
    window: u32,
    rect: (i32, i32, i32, i32),
    strategy: Strategy,
    /// `Plasma` yerleşimi: pencerede sunulan kare sayısı (Plasma'dan istenene dek sayılır).
    frames: u8,
    /// `Plasma` yerleşimi: Plasma'dan masaüstünü saydamlaştırması istendi mi?
    asked: bool,
    /// `Plasma` yerleşimi: pencere, Plasma'nın saydam masaüstünün altında mı?
    under: bool,
    /// `Plasma` yerleşimi: pencere yöneticisi ekranı birleştirmediği için mi üstte duruyor?
    unblended: bool,
}

#[cfg(target_os = "linux")]
impl Placed {
    /// Pencere, masaüstü katmanındaki öteki pencerelerin altında mı durmalı?
    fn lowered(&self) -> bool {
        match self.strategy {
            Strategy::Above => false,
            Strategy::Plasma => self.under,
            _ => true,
        }
    }
}

/// `Plasma` yerleşiminde pencere bu kadar kare sunduktan sonra Plasma'dan istenir: masaüstü
/// saydamlaştığında altında görülecek bir akvaryum olsun.
#[cfg(target_os = "linux")]
const HOST_AFTER: u8 = 3;

#[cfg(target_os = "linux")]
static PLACED: std::sync::Mutex<Option<Placed>> = std::sync::Mutex::new(None);
/// Son yoklamada basılı duran fare tuşları (bkz. `linux::x11::Pointer`).
#[cfg(target_os = "linux")]
static BUTTONS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

#[cfg(target_os = "linux")]
fn placed(handle: isize) -> Option<Placed> {
    PLACED.lock().ok().and_then(|p| *p).filter(|p| p.window == handle as u32)
}

/// Yerleşim kaydını değiştirir ve son hâlini döndürür.
#[cfg(target_os = "linux")]
fn update(handle: isize, change: impl FnOnce(&mut Placed)) -> Option<Placed> {
    let mut placed = PLACED.lock().ok()?;
    let p = placed.as_mut().filter(|p| p.window == handle as u32)?;
    change(p);
    Some(*p)
}

/// Masaüstü simgeleri ayrı ve saydam bir pencerede mi duruyor (bkz. modülün başı)?
#[cfg(target_os = "linux")]
fn icons_float_above(desktop: &str) -> bool {
    desktop.split(':').any(|d| matches!(d.trim().to_lowercase().as_str(), "gnome" | "x-cinnamon" | "cinnamon" | "budgie"))
}

/// Linux'ta duvar kâğıdının nasıl yerleşeceği: istenen (`--wallpaper-strategy`), yoksa masaüstü
/// ortamına uygun olan. Pencere açılmadan önce sorulur, çünkü `Bottom` yerleşiminde pencere
/// baştan pencere yöneticisinin dışında açılır.
#[cfg(target_os = "linux")]
pub fn plan(prefer: Option<Strategy>) -> Result<Strategy, String> {
    use super::linux::x11;
    if !x11::available() {
        return Err(super::tr("Duvar kâğıdı modu bu masaüstünde X11 ya da XWayland ister.", "Wallpaper mode needs X11 or XWayland on this desktop.").to_string());
    }
    Ok(match prefer {
        Some(s @ (Strategy::Above | Strategy::Below | Strategy::Bottom | Strategy::Plasma)) => s,
        // Wayland bileştiricileri, pencere yöneticisinin dışında açılan X11 pencerelerini (menüler
        // gibi) bütün pencerelerin üstünde gösterir: orada "en alta" yerleşim tersine, her şeyi
        // örterdi. Masaüstü katmanı olmayan bileştiricide (Sway, Hyprland…) duvar kâğıdı açılmaz.
        _ if !x11::manages_desktop_windows() && x11::is_xwayland() => {
            return Err(super::tr("Bu Wayland bileştiricisinde X11 pencereleri için masaüstü katmanı yok; duvar kâğıdı modu burada kullanılamıyor.", "This Wayland compositor has no desktop layer for X11 windows; wallpaper mode is not available here.").to_string())
        }
        _ if !x11::manages_desktop_windows() => Strategy::Bottom,
        _ if icons_float_above(&std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default()) => Strategy::Below,
        _ if super::linux::plasma::fits() => Strategy::Plasma,
        _ => Strategy::Above,
    })
}

/// Linux'ta pencere burada yalnızca hazırlanır; çağıran onu görünür yapar, sonra `settle` ile
/// yerine koyar.
#[cfg(target_os = "linux")]
pub fn attach(handle: isize, rect: (i32, i32, i32, i32), prefer: Option<Strategy>) -> Result<Attached, String> {
    let strategy = plan(prefer)?;
    super::linux::x11::prepare_desktop_window(handle as u32)?;
    if let Ok(mut placed) = PLACED.lock() {
        *placed = Some(Placed { window: handle as u32, rect, strategy, frames: 0, asked: false, under: false, unblended: false });
    }
    Ok(Attached { strategy, nested: false })
}

/// Görünür yapılan duvar kâğıdı penceresini masaüstündeki yerine ve sırasına koyar.
#[cfg(target_os = "linux")]
pub fn settle(handle: isize) {
    if let Some(p) = placed(handle) {
        super::linux::x11::place_desktop_window(p.window, p.rect, p.lowered());
    }
}

/// `Plasma` yerleşimi: pencerenin sırası, Plasma'nın ve pencere yöneticisinin şimdiki durumuna
/// göre belirlenir. Plasma'nın masaüstünün içinden alttaki pencereyi gösteren, pencere
/// yöneticisinin birleştirmesidir (compositing). O kapalıyken (kullanıcı kapattı, tam ekran bir
/// oyun durdurdu) saydam yerler siyah olurdu: akvaryum o sürece üste çıkar ve simgeleri örter.
#[cfg(target_os = "linux")]
fn arrange(p: &mut Placed) {
    use super::linux::{plasma, x11};
    if p.strategy != Strategy::Plasma || p.frames < HOST_AFTER {
        return;
    }
    let blended = x11::composited(p.window);
    if blended && !p.asked {
        p.asked = true;
        plasma::start(p.window, p.rect);
    }
    match plasma::state() {
        plasma::State::Failed if p.asked => {
            p.strategy = Strategy::Above;
            note!("duvar kâğıdı: {}; akvaryum simgelerin üstünde kalıyor", "wallpaper: {}; the aquarium stays on top of the icons", plasma::reason());
            return;
        }
        plasma::State::Clear if p.asked => {
            if blended {
                x11::see_through(Some(p.rect));
            }
            if blended && !p.under {
                note!("duvar kâğıdı: akvaryum artık Plasma'nın masaüstünün altında, simgeler üstte", "wallpaper: the aquarium is now under Plasma's desktop, with the icons on top");
            }
            p.under = blended;
        }
        _ => {}
    }
    if !blended && !p.unblended {
        note!("duvar kâğıdı: pencere yöneticisinin birleştirmesi (compositing) kapalı; açılana dek akvaryum simgelerin üstünde duruyor", "wallpaper: the window manager's compositing is off; until it is on, the aquarium stays on top of the icons");
    }
    p.unblended = !blended;
}

/// Pencereye bir kare sunuldu. `Plasma` yerleşiminde ilk kareler çizilince Plasma'dan masaüstünü
/// saydamlaştırması istenir.
#[cfg(target_os = "linux")]
pub fn presented(handle: isize) {
    let _ = update(handle, |p| {
        if p.strategy == Strategy::Plasma && p.frames < HOST_AFTER {
            p.frames += 1;
            arrange(p);
        }
    });
}

/// Saniyede bir çağrılır: pencere masaüstü katmanındaki yerini ve sırasını korur (masaüstü
/// ortamı kendi masaüstü penceresini sonradan açmış ya da yeniden başlamış olabilir).
#[cfg(target_os = "linux")]
pub fn tend(handle: isize) {
    if let Some(p) = update(handle, arrange) {
        super::linux::x11::tend_desktop_window(p.window, p.rect, p.lowered(), p.strategy != Strategy::Bottom);
    }
}

/// Linux'ta pencereyi çağıran gizler; burada yerleşim unutulur ve Plasma'nın duvar kâğıdı
/// akvaryuma çevrildiyse eskisi geri konur.
#[cfg(target_os = "linux")]
pub fn detach(handle: isize) {
    let gone = PLACED.lock().ok().and_then(|mut placed| if placed.is_some_and(|p| p.window == handle as u32) { placed.take() } else { None });
    if gone.is_some_and(|p| p.asked) {
        super::linux::plasma::stop();
    }
}

/// Pencereyi masaüstü katmanından hemen ayırır. Pencerenin yok edilmesi olay döngüsüne
/// bırakıldığı için (ve uygulama kapanırken hiç gerçekleşmeyebildiği için) son kare
/// masaüstünde asılı kalmasın diye önce gizlenir ve bağı koparılır.
#[cfg(windows)]
pub fn detach(handle: isize) {
    let hwnd = handle as HWND;
    unsafe {
        ShowWindow(hwnd, SW_HIDE);
        SetParent(hwnd, null_mut());
    }
}

#[cfg(target_os = "macos")]
pub fn detach(handle: isize) {
    unsafe { super::macos_ffi::pa_detach_wallpaper(handle as *mut std::ffi::c_void) };
}

#[cfg(target_os = "macos")]
pub fn set_regular_app(regular: bool) {
    unsafe {
        super::macos_ffi::pa_set_activation_policy(if regular { 1 } else { 0 });
    }
}

/// Masaüstünü yenileme yolları (hafiften ağıra).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Restore {
    /// Pencereleri geçersiz kılıp yeniden çizdir.
    Redraw,
    /// Gezgine "duvar kâğıdı ayarı değişti" bildirimi gönder (ayar değişmez).
    Notify,
    /// Windows'tan kayıtlı duvar kâğıdını yeniden yüklemesini iste.
    Reload,
}

/// Akvaryum kaldırıldıktan sonra masaüstünün eski görüntüsüne dönmesini sağlar.
#[cfg(windows)]
pub fn restore_desktop(how: Restore) {
    let Some(d) = find_desktop_quiet() else { return };
    unsafe {
        match how {
            Restore::Redraw => {
                for w in [d.workerw, d.progman] {
                    if !w.is_null() {
                        RedrawWindow(w, null(), null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW);
                    }
                }
            }
            Restore::Notify => {
                let mut result = 0usize;
                SendMessageTimeoutW(d.progman, WM_SETTINGCHANGE, SPI_SETDESKWALLPAPER as usize, 0, SMTO_NORMAL, 2000, &mut result);
            }
            Restore::Reload => {
                // Yol verilmeyince Windows, kayıtlı (kullanıcının seçtiği) duvar kâğıdını yeniden yükler.
                SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, null_mut(), SPIF_UPDATEINIFILE);
            }
        }
    }
}

#[cfg(not(windows))]
pub fn restore_desktop(_how: Restore) {}

/// Masaüstü katmanının bir bölgesinin ortalama rengi (tanılama).
#[cfg(windows)]
pub fn probe_mean(region: (i32, i32, i32, i32)) -> Option<(u32, u32, u32)> {
    let d = find_desktop_quiet()?;
    let root = if d.nested { d.progman } else { d.workerw };
    let (_, _, px) = capture_region(root as isize, region)?;
    let n = (px.len() / 4).max(1) as u64;
    let mut s = [0u64; 3];
    for p in px.chunks_exact(4) {
        for c in 0..3 {
            s[c] += p[c] as u64;
        }
    }
    Some(((s[0] / n) as u32, (s[1] / n) as u32, (s[2] / n) as u32))
}

#[cfg(not(windows))]
pub fn probe_mean(_region: (i32, i32, i32, i32)) -> Option<(u32, u32, u32)> {
    None
}

/// `find_desktop` gibi, ama Progman'a ileti göndermeden yalnızca bakar.
#[cfg(windows)]
fn find_desktop_quiet() -> Option<Desktop> {
    unsafe {
        let progman = FindWindowW(wide("Progman").as_ptr(), null());
        if progman.is_null() {
            return None;
        }
        let view = FindWindowExW(progman, null_mut(), wide("SHELLDLL_DefView").as_ptr(), null());
        let worker = FindWindowExW(progman, null_mut(), wide("WorkerW").as_ptr(), null());
        if !view.is_null() && !worker.is_null() {
            return Some(Desktop { progman, def_view: view, workerw: worker, nested: true });
        }
        let mut found = Search { def_view: null_mut(), workerw: null_mut() };
        EnumWindows(Some(enum_top), &mut found as *mut Search as LPARAM);
        Some(Desktop { progman, def_view: found.def_view, workerw: found.workerw, nested: false })
    }
}

/// Pencere hâlâ duruyor mu? Duvar kâğıdı penceresi masaüstü katmanının çocuğudur: Gezgin kapanınca
/// ya da katmanı yeniden kurunca onunla birlikte yok edilir.
#[cfg(windows)]
pub fn alive(handle: isize) -> bool {
    unsafe { IsWindow(handle as HWND) != 0 }
}

/// Masaüstü, simgelerin görünümüyle birlikte yerinde mi? Gezgin kapalıyken ya da daha açılırken değildir.
#[cfg(windows)]
pub fn desktop_ready() -> bool {
    find_desktop_quiet().is_some_and(|d| !d.def_view.is_null())
}

/// İmleç masaüstünün üstündeyse (başka bir pencerenin değil) pencere içi konumu.
#[cfg(windows)]
pub fn cursor_on_desktop(own: isize) -> Option<(i32, i32)> {
    let own = own as HWND;
    unsafe {
        let mut pt = POINT { x: 0, y: 0 };
        if GetCursorPos(&mut pt) == 0 {
            return None;
        }
        let under = WindowFromPoint(pt);
        if under.is_null() {
            return None;
        }
        let class = class_of(under);
        if under != own && !matches!(class.as_str(), "SysListView32" | "SHELLDLL_DefView" | "WorkerW" | "Progman") {
            return None;
        }
        let mut local = pt;
        ScreenToClient(own, &mut local);
        Some((local.x, local.y))
    }
}

#[cfg(target_os = "macos")]
pub fn cursor_on_desktop(own: isize) -> Option<(i32, i32)> {
    if own == 0 {
        return None;
    }
    let view = own as *mut std::ffi::c_void;
    let wid = unsafe { super::macos_ffi::pa_window_number(view) };
    let (mut x, mut y) = (0.0f64, 0.0f64);
    let ok = unsafe { super::macos_ffi::pa_cursor_on_desktop(view, wid, &mut x, &mut y) };
    (ok != 0).then(|| (x.round() as i32, y.round() as i32))
}

/// Linux'ta fareyi pencere kendisi alır. Yoklama yalnızca akvaryum başka bir masaüstü penceresinin
/// (saydam simge penceresinin ya da Plasma'nın masaüstünün) altındayken gerekir: imleç o pencerenin
/// üstündeyse yeri buradan okunur.
#[cfg(target_os = "linux")]
pub fn cursor_on_desktop(own: isize) -> Option<(i32, i32)> {
    use super::linux::x11::{self, Over};
    let placed = placed(own).filter(|p| p.strategy == Strategy::Below || (p.strategy == Strategy::Plasma && p.under))?;
    let pointer = x11::pointer(placed.window)?;
    BUTTONS.store(pointer.buttons as u32, std::sync::atomic::Ordering::Relaxed);
    (pointer.over == Over::Desktop).then(|| (pointer.x - placed.rect.0, pointer.y - placed.rect.1))
}

#[cfg(target_os = "linux")]
pub fn feed_button_down() -> bool {
    BUTTONS.load(std::sync::atomic::Ordering::Relaxed) & 1 != 0
}

#[cfg(target_os = "linux")]
pub fn startle_button_down() -> bool {
    BUTTONS.load(std::sync::atomic::Ordering::Relaxed) & 2 != 0
}

#[cfg(windows)]
pub fn feed_button_down() -> bool {
    // VK_LBUTTON = 1; en üst bit tuşun şu an basılı olduğunu gösterir.
    (unsafe { GetAsyncKeyState(1) } as u16 & 0x8000) != 0
}

/// Orta tuş (tekerlek tıklaması). Boş masaüstünde Windows bu tuşla bir şey yapmaz.
#[cfg(windows)]
pub fn startle_button_down() -> bool {
    // VK_MBUTTON = 4
    (unsafe { GetAsyncKeyState(4) } as u16 & 0x8000) != 0
}

#[cfg(target_os = "macos")]
pub fn cursor_on_desktop_span(parts: &[(i32, i32, i32, i32)], span_rect: (i32, i32, i32, i32), scale: f64) -> Option<(i32, i32)> {
    let rects: Vec<super::macos_ffi::PaRect> = parts.iter().map(|s| super::macos_ffi::PaRect { x: s.0, y: s.1, w: s.2, h: s.3 }).collect();
    let span = super::macos_ffi::PaRect { x: span_rect.0, y: span_rect.1, w: span_rect.2, h: span_rect.3 };
    let (mut x, mut y) = (0.0f64, 0.0f64);
    let ok = unsafe { super::macos_ffi::pa_cursor_on_desktop_span(rects.as_ptr(), rects.len() as i32, span, scale, &mut x, &mut y) };
    (ok != 0).then(|| (x.round() as i32, y.round() as i32))
}

#[cfg(target_os = "macos")]
pub fn desktop_covered_all(screens: &[(i32, i32, i32, i32)]) -> bool {
    !screens.is_empty() && covered_screens(0, screens).iter().all(|c| *c)
}

#[cfg(target_os = "macos")]
pub fn feed_button_down() -> bool {
    let (mut left, mut opt) = (0u8, 0u8);
    unsafe { super::macos_ffi::pa_mouse_buttons(&mut left, std::ptr::null_mut(), &mut opt) };
    left != 0 && opt == 0
}

/// Middle-click or Option+left-click (for MacBook trackpads) startles the fish.
#[cfg(target_os = "macos")]
pub fn startle_button_down() -> bool {
    let (mut left, mut mid, mut opt) = (0u8, 0u8, 0u8);
    unsafe { super::macos_ffi::pa_mouse_buttons(&mut left, &mut mid, &mut opt) };
    mid != 0 || (left != 0 && opt != 0)
}

/// Bir pencere (sol, üst, sağ, alt) bir ekranı (x, y, genişlik, yükseklik) neredeyse tümüyle kaplıyor mu?
/// Büyütülmüş pencerelerin açıkta bıraktığı yer panelindir; ötekiler için ayrıca `fills` gerekir.
#[cfg(any(windows, target_os = "linux", test))]
fn covers(win: (i32, i32, i32, i32), screen: (i32, i32, i32, i32)) -> bool {
    let w = (win.2.min(screen.0 + screen.2) - win.0.max(screen.0)).max(0) as f32;
    let h = (win.3.min(screen.1 + screen.3) - win.1.max(screen.1)).max(0) as f32;
    screen.2 > 0 && screen.3 > 0 && w * h >= 0.9 * screen.2 as f32 * screen.3 as f32
}

/// Bir pencere, ekranın panellerden kalan yerini (sol, üst, sağ, alt) dolduruyor mu? Büyütülmemiş
/// bir pencerenin kenarında kalan şeritte akvaryum görünür: orada saniyede 2 kare takılma olurdu.
#[cfg(any(windows, target_os = "linux", test))]
fn fills(win: (i32, i32, i32, i32), free: (i32, i32, i32, i32)) -> bool {
    // Yuvarlamadan kalan birkaç piksel göze çarpmaz.
    const SLACK: i32 = 4;
    win.0 <= free.0 + SLACK && win.1 <= free.1 + SLACK && win.2 >= free.2 - SLACK && win.3 >= free.3 - SLACK
}

/// Bir ekranın (x, y, genişlik, yükseklik) görev çubuğundan ve panellerden kalan yeri (sol, üst, sağ, alt).
#[cfg(windows)]
pub fn free_area(screen: (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
    let middle = POINT { x: screen.0 + screen.2 / 2, y: screen.1 + screen.3 / 2 };
    unsafe {
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(MonitorFromPoint(middle, MONITOR_DEFAULTTONEAREST), &mut info) == 0 {
            return (screen.0, screen.1, screen.0 + screen.2, screen.1 + screen.3);
        }
        (info.rcWork.left, info.rcWork.top, info.rcWork.right, info.rcWork.bottom)
    }
}

#[cfg(target_os = "linux")]
pub fn free_area(screen: (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
    super::linux::x11::free_area(screen)
}

#[cfg(windows)]
struct CoverSearch {
    own: HWND,
    foreground: HWND,
    screens: Vec<(i32, i32, i32, i32)>,
    covered: Vec<bool>,
}

#[cfg(windows)]
unsafe extern "system" fn enum_cover(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let search = &mut *(lparam as *mut CoverSearch);
    if hwnd == search.own || IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
        return 1;
    }
    // Öndeki pencere ekranı kaplıyorsa yeter (tam ekran oyun, kenarlıksız pencere). Arkadaki
    // pencerelerden yalnızca büyütülmüş, olağan pencereler sayılır: görünmez yardımcı pencereler
    // ve saydam katmanlar masaüstünü gizlemez, onlar yüzünden akvaryum yavaşlatılmamalı.
    if hwnd != search.foreground {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        if ex & (WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_LAYERED) != 0 || IsZoomed(hwnd) == 0 {
            return 1;
        }
    }
    if matches!(class_of(hwnd).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "SysListView32" | "SHELLDLL_DefView") {
        return 1;
    }
    // Başka bir sanal masaüstündeki ya da askıya alınmış uygulamaların pencereleri "görünür"
    // sayılır ama ekranda değildir.
    let mut cloaked = 0u32;
    if DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED as u32, &mut cloaked as *mut u32 as *mut c_void, 4) >= 0 && cloaked != 0 {
        return 1;
    }
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    if GetWindowRect(hwnd, &mut r) == 0 {
        return 1;
    }
    // Büyütülmemiş pencerenin çevresinde, boyutunu değiştirmeye yarayan görünmez bir pay vardır:
    // görünen kenarlarını DWM bilir.
    let filling = IsZoomed(hwnd) != 0;
    let mut seen = r;
    if !filling && DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS as u32, &mut seen as *mut RECT as *mut c_void, std::mem::size_of::<RECT>() as u32) >= 0 {
        r = seen;
    }
    let win = (r.left, r.top, r.right, r.bottom);
    for (i, screen) in search.screens.iter().enumerate() {
        if covers(win, *screen) && (filling || fills(win, free_area(*screen))) {
            search.covered[i] = true;
        }
    }
    1
}

/// Verilen ekranların her biri bir pencereyle (neredeyse) tümüyle kaplı mı?
#[cfg(windows)]
pub fn covered_screens(own: isize, screens: &[(i32, i32, i32, i32)]) -> Vec<bool> {
    let mut search = CoverSearch { own: own as HWND, foreground: unsafe { GetForegroundWindow() }, screens: screens.to_vec(), covered: vec![false; screens.len()] };
    unsafe { EnumWindows(Some(enum_cover), &mut search as *mut CoverSearch as LPARAM) };
    search.covered
}

#[cfg(target_os = "macos")]
pub fn covered_screens(own: isize, screens: &[(i32, i32, i32, i32)]) -> Vec<bool> {
    if screens.is_empty() {
        return Vec::new();
    }
    let own_wid = if own == 0 { 0 } else { unsafe { super::macos_ffi::pa_window_number(own as *mut std::ffi::c_void) } };
    let rects: Vec<super::macos_ffi::PaRect> = screens.iter().map(|s| super::macos_ffi::PaRect { x: s.0, y: s.1, w: s.2, h: s.3 }).collect();
    let mut flags = vec![0u8; screens.len()];
    unsafe { super::macos_ffi::pa_covered_screens(own_wid, rects.as_ptr(), rects.len() as i32, flags.as_mut_ptr()) };
    flags.into_iter().map(|f| f != 0).collect()
}

/// Linux: pencere yöneticisinin bildirdiği pencerelere bakılır. Wayland oturumunda yalnızca
/// XWayland üstünden çalışan pencereler görünür; ötekiler için ekranın kaplı olduğu anlaşılamaz.
#[cfg(target_os = "linux")]
pub fn covered_screens(own: isize, screens: &[(i32, i32, i32, i32)]) -> Vec<bool> {
    use super::linux::x11;
    let windows = x11::covering_windows(own as u32);
    screens.iter().map(|s| windows.iter().any(|(w, filling)| covers(*w, *s) && (*filling || fills(*w, x11::free_area(*s))))).collect()
}

/// Akvaryumun göründüğü ekranların hepsi kaplıysa masaüstü görünmüyordur. Akvaryum iki ekrana
/// yayılmışken biri açıkta kalıyorsa görünüyor sayılır.
pub fn desktop_covered(own: isize, screens: &[(i32, i32, i32, i32)]) -> bool {
    !screens.is_empty() && covered_screens(own, screens).iter().all(|c| *c)
}

/// Bir pencerenin iç içe kaçıncı ataya kadar kimin çocuğu olduğunu yazar (tanılama için).
#[cfg(windows)]
pub fn describe(handle: isize) -> String {
    let mut out = String::new();
    let mut cur = handle as HWND;
    for _ in 0..6 {
        if cur.is_null() {
            break;
        }
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        unsafe { GetWindowRect(cur, &mut r) };
        let ex = unsafe { GetWindowLongPtrW(cur, GWL_EXSTYLE) } as u32;
        out.push_str(&format!("{}[{},{} {}x{}{}] <- ", class_of(cur), r.left, r.top, r.right - r.left, r.bottom - r.top, if ex & WS_EX_LAYERED != 0 { " layered" } else { "" }));
        cur = unsafe { GetParent(cur) };
    }
    out.trim_end_matches(" <- ").to_string()
}

#[cfg(target_os = "macos")]
pub fn describe(handle: isize) -> String {
    let wid = unsafe { super::macos_ffi::pa_window_number(handle as *mut std::ffi::c_void) };
    format!("NSWindow#{wid} (kCGDesktopWindowLevel)")
}

#[cfg(target_os = "linux")]
pub fn describe(handle: isize) -> String {
    super::linux::x11::describe(handle as u32)
}

/// Öz sınama (Linux): ekranın o bölgesinde o an ne göründüğü.
#[cfg(target_os = "linux")]
pub fn capture_region(_root: isize, region: (i32, i32, i32, i32)) -> Option<(u32, u32, Vec<u8>)> {
    super::linux::x11::capture(region)
}

/// Öz sınama: bir üst düzey pencereyi (masaüstü katmanını) Windows'a çizdirir ve istenen
/// bölgesini RGBA olarak döndürür. Görüntü süreçten dışarı çıkmaz; yalnızca çizdiğimiz
/// kareyle karşılaştırmak için kullanılır. `region`: ekran koordinatlarında (x, y, g, y).
#[cfg(windows)]
pub fn capture_region(root: isize, region: (i32, i32, i32, i32)) -> Option<(u32, u32, Vec<u8>)> {
    let root = root as HWND;
    unsafe {
        if root.is_null() {
            return None;
        }
        let mut rr = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        GetWindowRect(root, &mut rr);
        let (rw, rh) = (rr.right - rr.left, rr.bottom - rr.top);
        if rw <= 0 || rh <= 0 {
            return None;
        }
        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = rw;
        info.bmiHeader.biHeight = -rh; // yukarıdan aşağı
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut bits: *mut c_void = null_mut();
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bmp.is_null() || bits.is_null() {
            DeleteDC(dc);
            ReleaseDC(null_mut(), screen);
            return None;
        }
        let old = SelectObject(dc, bmp);
        // 2 = PW_RENDERFULLCONTENT: ekran kartıyla çizilen içerik de yakalanır.
        let ok = PrintWindow(root, dc, 2);
        let mut out = None;
        if ok != 0 {
            let src = std::slice::from_raw_parts(bits as *const u8, (rw * rh * 4) as usize);
            let (x0, y0) = (region.0 - rr.left, region.1 - rr.top);
            let (w, h) = (region.2.min(rw - x0), region.3.min(rh - y0));
            if x0 >= 0 && y0 >= 0 && w > 0 && h > 0 {
                let mut rgba = Vec::with_capacity((w * h * 4) as usize);
                for y in 0..h {
                    let row = (((y0 + y) * rw + x0) * 4) as usize;
                    for p in src[row..row + (w * 4) as usize].chunks_exact(4) {
                        rgba.extend_from_slice(&[p[2], p[1], p[0], 255]);
                    }
                }
                out = Some((w as u32, h as u32, rgba));
            }
        }
        SelectObject(dc, old);
        DeleteObject(bmp);
        DeleteDC(dc);
        ReleaseDC(null_mut(), screen);
        out
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn capture_region(_root: isize, _region: (i32, i32, i32, i32)) -> Option<(u32, u32, Vec<u8>)> {
    None
}

/// Pencerenin en üst atası (bağlandığı masaüstü katmanı).
#[cfg(windows)]
pub fn root_of(handle: isize) -> isize {
    unsafe { GetAncestor(handle as HWND, GA_ROOT) as isize }
}

#[cfg(not(windows))]
pub fn root_of(handle: isize) -> isize {
    handle
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_covers_a_screen_only_when_it_hides_nearly_all_of_it() {
        let screen = (1920, 4, 1920, 1080);
        // Büyütülmüş pencere: kenarları ekranın biraz dışına taşar, görev çubuğunu açıkta bırakır.
        assert!(covers((1912, -4, 3848, 1044), screen));
        // Tam ekran.
        assert!(covers((1920, 4, 3840, 1084), screen));
        // Yarım ekran, öteki ekrandaki pencere, boş dikdörtgen.
        assert!(!covers((1920, 4, 2880, 1084), screen));
        assert!(!covers((0, 0, 1920, 1080), screen));
        assert!(!covers((0, 0, 0, 0), screen));
        // İki ekrana yayılmış dev pencere ikisini de kaplar.
        assert!(covers((0, 0, 3840, 1084), screen) && covers((0, 0, 3840, 1084), (0, 0, 1920, 1080)));
        assert!(!covers((0, 0, 100, 100), (0, 0, 0, 0)));
    }

    #[test]
    fn a_window_that_leaves_a_strip_open_does_not_hide_the_aquarium() {
        // Üstte 38 piksellik panel, solda 112 piksel açık: ekranın %90,9'u kaplı ama şerit görünüyor.
        let (screen, free) = ((0, 0, 1920, 1080), (0, 38, 1920, 1080));
        let browser = (112, 38, 1920, 1080);
        assert!(covers(browser, screen) && !fills(browser, free));
        // Panelden kalan yerin tamamı, kenarlıksız tam ekran, yuvarlamadan kalan piksel.
        assert!(fills((0, 38, 1920, 1080), free) && fills((0, 0, 1920, 1080), free));
        assert!(fills((1, 39, 1918, 1079), free));
        // Panel yokken üstte kalan şerit de görünür.
        assert!(!fills((0, 38, 1920, 1080), (0, 0, 1920, 1080)));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_aquarium_goes_under_the_icons_only_where_they_float() {
        // Simgeleri ayrı, saydam bir pencerede tutan masaüstleri.
        for desktop in ["GNOME", "ubuntu:GNOME", "X-Cinnamon", "Budgie:GNOME", "pop:GNOME"] {
            assert!(icons_float_above(desktop), "{desktop}");
        }
        // Simgeleri duvar kâğıdıyla birlikte çizenler ve simgesiz pencere yöneticileri.
        for desktop in ["KDE", "XFCE", "MATE", "LXQt", "i3", "sway", "Hyprland", ""] {
            assert!(!icons_float_above(desktop), "{desktop}");
        }
    }

    #[test]
    fn no_screens_means_nothing_is_covered() {
        assert!(!desktop_covered(0, &[]));
        assert_eq!(covered_screens(0, &[(0, 0, 1920, 1080), (1920, 0, 1920, 1080)]).len(), 2);
    }
}
