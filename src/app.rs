//! Uygulamanın çekirdeği: veri kaynağı, simülasyon, çizim ve bilgi katmanı bir arada.
//!
//! Pencereden bağımsızdır; ekran dışı çizimde (`--shot`) de aynen kullanılır.

use crate::flags::FlagAtlas;
use crate::gfx::fishdraw::FishInstance;
use crate::gfx::renderer::{BubbleInstance, Frame, Renderer};
use crate::gfx::ui::Painter;
use crate::gfx::{Globals, Gpu};
use crate::fish::species::SpeciesId;
use crate::hud::{self, Hud, Labels, ToastKind};
use crate::lang::{self, Msg};
use crate::scene::env::floor_height;
use crate::scene::place::Place;
use crate::scene::{self, Camera, SURFACE_Y};
use crate::sim::World;
use crate::sys::demo::Demo;
use crate::sys::{self, procs, Category, Snapshot};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct Options {
    pub demo: bool,
    /// Günün saatini sabitler (0..24); yoksa bilgisayarın saati kullanılır.
    pub hour: Option<f32>,
    /// Elle seçilmiş gün saati (0 sabah .. 3 gece).
    pub tod: Option<usize>,
    /// The background.
    pub place: Place,
    pub labels: Labels,
    pub panel: bool,
    /// Panelin yeri (bkz. `hud::HOME`).
    pub panel_at: (f32, f32),
    pub help: bool,
    /// İç çizim ölçeği (0.3..1); yoksa ekran boyutuna göre seçilir.
    pub scale: Option<f32>,
    pub ui_scale: Option<f32>,
    pub seed: u64,
}

enum Source {
    Real { rx: Receiver<Snapshot>, stop: Arc<AtomicBool> },
    Demo { demo: Box<Demo>, acc: f32 },
}

impl Drop for Source {
    fn drop(&mut self) {
        if let Source::Real { stop, .. } = self {
            stop.store(true, Ordering::Relaxed);
        }
    }
}

fn real_source() -> Source {
    let (tx, rx) = channel();
    let stop = Arc::new(AtomicBool::new(false));
    procs::spawn(tx, stop.clone(), Duration::from_millis(1500), Box::new(|| {}));
    Source::Real { rx, stop }
}

/// Gölgelendirici zamanı bu kadar saniyede bir başa döner (yaklaşık 9 saat). Bu aralıkta tek
/// duyarlıklı sayının adımı 4 ms'nin altında kalır; hareket pürüzsüz görünür.
const SHADER_TIME_WRAP: f64 = 32768.0;

/// Elle seçilebilen gün saatleri: (saat, adı).
const TIMES: [(f32, Msg); 4] = [(7.1, Msg::TimeMorning), (13.0, Msg::TimeNoon), (18.9, Msg::TimeSunset), (23.5, Msg::TimeNight)];

/// Çıktı boyutuna göre üst sınır. --scale verilirse ölçek sabit kalır.
fn scene_scale(w: u32, h: u32, requested: Option<f32>) -> f32 {
    if let Some(scale) = requested {
        return scale;
    }
    let pixels = (w as f32 * h as f32).max(1.0);
    (2_800_000.0 / pixels).sqrt().clamp(0.5, 1.0)
}

struct SceneScale {
    requested: Option<f32>,
    ceiling: f32,
    level: i32,
    slow: u8,
    fast: u8,
    wait: u8,
    probing: bool,
}

impl SceneScale {
    const RECOVERY: u8 = 10;

    fn new(w: u32, h: u32, requested: Option<f32>) -> Self {
        Self { requested, ceiling: scene_scale(w, h, requested), level: 0, slow: 0, fast: 0, wait: Self::RECOVERY, probing: false }
    }

    fn value(&self) -> f32 {
        self.requested.unwrap_or_else(|| (self.ceiling * 0.82_f32.powi(self.level)).max(0.5))
    }

    // Saniyede bir, gerçekleşen hızın hedefe oranı. Kapalı masaüstü ölçüme katılmaz.
    fn update(&mut self, ratio: Option<f32>) -> Option<f32> {
        if self.requested.is_some() {
            return None;
        }
        self.slow = if ratio.is_some_and(|r| r < 0.78) { self.slow.saturating_add(1) } else { 0 };
        self.fast = if ratio.is_some_and(|r| r >= 0.95) { self.fast.saturating_add(1) } else { 0 };
        if self.slow >= 3 && self.value() > 0.5 {
            self.slow = 0;
            self.level += 1;
            if self.probing {
                self.wait = (self.wait * 2).min(120);
                self.probing = false;
            }
            return Some(self.value());
        }
        // Başarılı denemeden sonra kısa beklemeye dön. Başarısızsa 20, 40, 80, 120 sn bekle.
        if self.fast >= Self::RECOVERY && self.probing {
            self.probing = false;
            self.wait = Self::RECOVERY;
        }
        if self.level > 0 && self.fast >= self.wait {
            self.fast = 0;
            self.level -= 1;
            self.probing = true;
            return Some(self.value());
        }
        None
    }
}

/// Bilgi panelinin fareyle tutulduğu an.
struct Grab {
    /// İmlecin, panelin sol üst köşesine uzaklığı.
    offset: (f32, f32),
    /// Tuşa basılan yer. Panel, imleç buradan biraz uzaklaşınca oynar: tıklarken kaymasın.
    from: (f32, f32),
    moved: bool,
}

pub struct Core {
    pub gpu: Gpu,
    pub renderer: Renderer,
    pub painter: Painter,
    pub flags: FlagAtlas,
    pub world: World,
    pub hud: Hud,
    source: Source,
    /// Başlangıçtan beri geçen süre (sn). Çift duyarlıklı: tek duyarlıklı sayaç günler
    /// sonra kare süresinden iri adımlara düşer ve zaman takılırdı.
    pub time: f64,
    drift: f64,
    hour_fixed: Option<f32>,
    tod: Option<usize>,
    place: Place,
    /// İmlecin pencere içindeki konumu (piksel).
    pub cursor: Option<(f32, f32)>,
    pub ui_scale: f32,
    pub wallpaper: bool,
    /// Duvar kâğıdı modunda yardım satırı klavye kısayollarını anlatsın (bkz. `hud::View::keys`).
    pub wallpaper_keys: bool,
    /// Yazıların yerleşeceği alan (pencere içi piksel: sol, üst, genişlik, yükseklik); `None` ise
    /// pencerenin tamamı. Birden çok ekrana yayılmış duvar kâğıdında ana ekrandır.
    pub hud_area: Option<(i32, i32, i32, i32)>,
    /// Duvar kâğıdında masaüstünün kendi panellerinden (görev çubuğu) kalan yer: pencere içi piksel,
    /// [sol, üst, sağ, alt]. Bilinmiyorsa ya da pencerenin altında panel kalmıyorsa `None`.
    pub room: Option<[f32; 4]>,
    /// Fareyle tutulan bilgi paneli.
    grab: Option<Grab>,
    /// Dondurulmuşken zaman ilerlemez (duvar kâğıdı öz sınaması için).
    pub frozen: bool,
    scale: SceneScale,
    lists: Vec<Vec<FishInstance>>,
    bubbles: Vec<BubbleInstance>,
    known: HashMap<String, String>,
    primed: bool,
    seed: u64,
}

impl Core {
    pub fn new(gpu: Gpu, out_format: wgpu::TextureFormat, w: u32, h: u32, opts: &Options) -> Core {
        sys::memory_mark("başlangıç", "start");
        let assets = crate::fish::build_assets_here();
        sys::memory_mark("balık modelleri ve dokuları üretildi", "fish models and textures generated");
        let scenery = scene::env::build(7, opts.place);
        let flags = FlagAtlas::new();
        sys::memory_mark("sahne ve bayraklar üretildi", "scenery and flags generated");
        let mut renderer = Renderer::new(&gpu, out_format, w, h, &assets, &scenery, &flags.pixels);
        sys::memory_mark("çizici kuruldu", "renderer created");
        // Ekran kartına yüklenen üretim verisi (dokular, sahne geometrisi) artık gerekmez.
        let scene::env::Scenery { verts, idx, obstacles, anemone, vents, .. } = scenery;
        drop(assets);
        drop((verts, idx));
        sys::memory_mark("üretim verisi bırakıldı", "generation data released");
        let scale = SceneScale::new(w, h, opts.scale);
        renderer.resize(&gpu, w, h, scale.value());
        let mut world = World::new(opts.seed, w.max(1) as f32 / h.max(1) as f32, Vec::new(), anemone);
        world.set_scenery(obstacles, anemone, vents);
        let mut hud = Hud::new();
        hud.labels = opts.labels;
        hud.panel = opts.panel;
        hud.panel_at = opts.panel_at;
        if !opts.help {
            hud.help = 0.0;
        }
        let source = if opts.demo { Source::Demo { demo: Box::new(Demo::new(opts.seed)), acc: 10.0 } } else { real_source() };
        sys::memory_mark("dünya ve veri kaynağı", "world and data source");
        let painter = Painter::new();
        sys::memory_mark("yazı tipleri", "fonts");
        Core {
            gpu,
            renderer,
            painter,
            flags,
            world,
            hud,
            source,
            time: 0.0,
            drift: 0.0,
            hour_fixed: opts.hour,
            tod: opts.tod.filter(|i| *i < TIMES.len()),
            place: opts.place,
            cursor: None,
            ui_scale: opts.ui_scale.unwrap_or(1.0),
            wallpaper: false,
            wallpaper_keys: false,
            hud_area: None,
            room: None,
            grab: None,
            frozen: false,
            scale,
            lists: Vec::new(),
            bubbles: Vec::new(),
            known: HashMap::new(),
            primed: false,
            seed: opts.seed,
        }
    }

    pub fn is_demo(&self) -> bool {
        matches!(self.source, Source::Demo { .. })
    }

    /// Gerçek süreçler ile gösterim verisi arasında geçiş yapar.
    pub fn set_demo(&mut self, on: bool) {
        if on == self.is_demo() {
            return;
        }
        self.source = if on { Source::Demo { demo: Box::new(Demo::new(self.seed)), acc: 10.0 } } else { real_source() };
        // Balıkların hepsi değişeceği için tek tek bildirim gösterilmez.
        self.primed = false;
        let text = self.hud.t(if on { Msg::DemoData } else { Msg::RealProcesses });
        self.hud.say(text.to_string());
    }

    /// Dil değiştikten sonra çağrılır: metinler hemen, program adları ilk veriyle yenilenir.
    pub fn language_changed(&mut self) {
        self.hud.lang = lang::current();
        if let Source::Demo { acc, .. } = &mut self.source {
            // Demo verisi beklemeden yeni dilde üretilsin.
            *acc = 10.0;
        }
        // Adlar değiştiği için "girdi / gitti" bildirimi üretilmesin; eski dilde yazılmış
        // bildirimler de ekranda kalmasın.
        self.primed = false;
        self.hud.toasts.clear();
        // Bildirim yeni dilde yazılır; dilin adı kendi dilindedir.
        let now = lang::current();
        let msg = if lang::choice().is_some() { Msg::LanguageIs } else { Msg::LanguageFollowsWindows };
        self.hud.say(lang::fill(lang::in_lang(msg, now), &[now.native_name()]));
    }

    pub fn hour(&self) -> f32 {
        match self.tod {
            Some(i) => TIMES[i].0,
            None => self.hour_fixed.unwrap_or_else(sys::local_hour),
        }
    }

    pub fn tod(&self) -> Option<usize> {
        self.tod
    }

    /// Günün saatini sabitler (tanıtım görüntülerinde gün döngüsünü göstermek için); `None`
    /// bilgisayarın saatine döner.
    pub fn set_hour(&mut self, hour: Option<f32>) {
        self.hour_fixed = hour;
        self.tod = None;
    }

    fn tod_name(&self) -> &'static str {
        match self.tod {
            Some(i) => lang::text(TIMES[i].1),
            None => "",
        }
    }

    /// Günün saati: otomatik → sabah → öğle → gün batımı → gece → otomatik.
    pub fn cycle_time(&mut self) {
        self.tod = match self.tod {
            None => Some(0),
            Some(i) if i + 1 < TIMES.len() => Some(i + 1),
            Some(_) => None,
        };
        let text = match self.tod {
            Some(_) => self.tod_name().to_string(),
            None => self.hud.t(Msg::TimeSystemClock).to_string(),
        };
        self.hud.say(text);
    }

    pub fn place(&self) -> Place {
        self.place
    }

    /// Shows another background.
    pub fn set_place(&mut self, place: Place) {
        if place != self.place {
            self.place = place;
            let scenery = scene::env::build(7, place);
            self.renderer.set_scenery(&self.gpu, &scenery);
            self.world.set_scenery(scenery.obstacles, scenery.anemone, scenery.vents);
        }
        let text = lang::fill(self.hud.t(Msg::SceneIs), &[lang::text(place.title())]);
        self.hud.say(text);
    }

    pub fn out_size(&self) -> (u32, u32) {
        self.renderer.out_size()
    }

    pub fn resize(&mut self, w: u32, h: u32) {
        self.scale = SceneScale::new(w, h, self.scale.requested);
        self.renderer.resize(&self.gpu, w, h, self.scale.value());
        self.world.set_aspect(w.max(1) as f32 / h.max(1) as f32);
    }

    pub fn adapt_scale(&mut self, sample: Option<(f32, f32)>) {
        let previous = self.scale.value();
        let ratio = sample.map(|(fps, target)| fps / target);
        if let (Some(scale), Some((fps, _))) = (self.scale.update(ratio), sample) {
            if scale < previous {
                note!("kare hızı düşük ({:.0}/sn): çizim ölçeği {:.2} -> {:.2}", "low frame rate ({:.0}/s): render scale {:.2} -> {:.2}", fps, previous, scale);
            } else {
                note!("kare hızı düzeldi ({:.0}/sn): çizim ölçeği {:.2} -> {:.2}", "frame rate recovered ({:.0}/s): render scale {:.2} -> {:.2}", fps, previous, scale);
            }
            let (w, h) = self.out_size();
            self.renderer.resize(&self.gpu, w, h, scale);
        }
    }

    fn camera(&self) -> Camera {
        let (w, h) = self.out_size();
        Camera::new(w as f32 / h as f32, self.time)
    }

    /// Anahtarı verilen programın balığının ekrandaki yeri (ör. "chrome").
    pub fn screen_pos_of(&self, key: &str) -> Option<(f32, f32)> {
        let (w, h) = self.out_size();
        let cam = self.camera();
        if key == "gpu" {
            return cam.project(self.world.jelly()?.0, w as f32, h as f32).map(|p| (p.0.x, p.0.y));
        }
        let f = self.world.fish.iter().find(|f| f.info.key.eq_ignore_ascii_case(key))?;
        cam.project(f.pos, w as f32, h as f32).map(|p| (p.0.x, p.0.y))
    }

    fn apply(&mut self, snap: Snapshot) {
        let mut now: HashMap<String, String> = HashMap::with_capacity(snap.entries.len());
        for e in &snap.entries {
            if e.category != Category::SystemHost {
                now.insert(e.key.clone(), e.title().to_string());
            }
        }
        if self.primed {
            let joined: Vec<&String> = now.iter().filter(|(k, _)| !self.known.contains_key(*k)).map(|(_, v)| v).collect();
            let left: Vec<&String> = self.known.iter().filter(|(k, _)| !now.contains_key(*k)).map(|(_, v)| v).collect();
            // Toplu değişimlerde (ör. veri kaynağı değişince) ekranı bildirimle doldurma.
            if joined.len() + left.len() <= 4 {
                for name in joined {
                    let text = lang::fill(self.hud.t(Msg::JoinedTank), &[name]);
                    self.hud.toast(text, ToastKind::Joined);
                }
                for name in left {
                    let text = lang::fill(self.hud.t(Msg::SwamAway), &[name]);
                    self.hud.toast(text, ToastKind::Left);
                }
            }
        }
        let primed = self.primed;
        self.known = now;
        self.primed = true;
        self.world.apply_snapshot(snap);
        // Çalışırken büyüyüp balinaya dönüşen program bildirilir (veri kaynağı değişirken değil).
        for (key, species) in std::mem::take(&mut self.world.evolved) {
            if let (true, SpeciesId::Whale, Some(name)) = (primed, species, self.known.get(&key)) {
                let text = lang::fill(self.hud.t(Msg::BecameWhale), &[name]);
                self.hud.toast(text, ToastKind::Grew);
            }
        }
    }

    /// Tanılama: örnek verideki bir programın belleğini (MB) değiştirir. Örnek veride değilse ya
    /// da program yoksa `false`.
    pub fn demo_memory(&mut self, key: &str, mem_mb: f32) -> bool {
        match &mut self.source {
            Source::Demo { demo, .. } => demo.set_memory(key, mem_mb),
            _ => false,
        }
    }

    fn poll_source(&mut self, dt: f32) -> Option<Snapshot> {
        match &mut self.source {
            Source::Real { rx, .. } => {
                let mut last = None;
                while let Ok(s) = rx.try_recv() {
                    last = Some(s);
                }
                last
            }
            Source::Demo { demo, acc } => {
                *acc += dt;
                if *acc >= 1.5 {
                    *acc = 0.0;
                    Some(demo.step(1.5))
                } else {
                    None
                }
            }
        }
    }

    /// Simülasyonu `dt` saniye ilerletir.
    pub fn tick(&mut self, dt: f32) {
        if self.frozen {
            return;
        }
        let dt = dt.clamp(0.0, 0.1);
        self.time += dt as f64;
        self.drift += dt as f64 * (0.0035 + 0.012 * self.world.current() as f64);
        if let Some(snap) = self.poll_source(dt) {
            self.apply(snap);
        }
        let (w, h) = self.out_size();
        let cam = self.camera();
        // Panelin üstündeyken arkasındaki balık seçilmez; imleç bir bayrağın üstündeyse o
        // ülkeye bağlı balıklar vurgulanır.
        // Panel taşınırken imleç, kenarda duran panelin dışına çıkabilir: o sırada da balık seçilmez.
        let over_panel = self.grab.is_some() || self.hud.over_panel(self.cursor);
        self.world.jelly_hover = !over_panel && self.cursor.is_some_and(|c| self.world.over_jelly(&cam, c.0, c.1, w as f32, h as f32));
        self.world.hovered = if over_panel || self.world.jelly_hover { None } else { self.cursor.and_then(|c| self.world.pick(&cam, c.0, c.1, w as f32, h as f32)) };
        self.world.highlight = match self.hud.flag_hover {
            Some(hud::FlagHover::Country(code)) if over_panel => Some(code),
            _ => None,
        };
        let flags = &mut self.flags;
        self.world.update(dt, &mut |code| flags.cell(code) as i32);
        self.hud.update(dt);
    }

    /// Yazı alanı [sol, üst, sağ, alt]: seçilen alan pencerenin içindeyse o, değilse pencerenin tamamı.
    fn hud_rect(&self, w: u32, h: u32) -> [f32; 4] {
        match self.hud_area {
            Some((x, y, aw, ah)) if aw >= 320 && ah >= 240 && x >= 0 && y >= 0 && x + aw <= w as i32 && y + ah <= h as i32 => [x as f32, y as f32, (x + aw) as f32, (y + ah) as f32],
            _ => [0.0, 0.0, w as f32, h as f32],
        }
    }

    /// Yazı alanının, masaüstünün kendi panellerinden kalan kısmı.
    fn hud_room(&self, w: u32, h: u32) -> [f32; 4] {
        let area = self.hud_rect(w, h);
        let Some(free) = self.room else { return area };
        let room = [area[0].max(free[0]), area[1].max(free[1]), area[2].min(free[2]), area[3].min(free[3])];
        // Anlamsız bir ölçü yazıları köşeye sıkıştırmasın.
        if room[2] - room[0] >= 320.0 && room[3] - room[1] >= 240.0 {
            room
        } else {
            area
        }
    }

    /// Sol tuşa basıldı. İmleç bilgi panelinin üstündeyse panel tutulur ve `true` döner.
    pub fn grab_panel(&mut self, x: f32, y: f32) -> bool {
        let Some(panel) = self.hud.panel_rect.filter(|_| self.hud.over_panel(Some((x, y)))) else { return false };
        self.grab = Some(Grab { offset: (x - panel[0], y - panel[1]), from: (x, y), moved: false });
        true
    }

    /// İmleç oynadı: tutulan panel onunla gider.
    pub fn drag_panel(&mut self, x: f32, y: f32) {
        let (w, h) = self.out_size();
        let room = self.hud_room(w, h);
        let Some(grab) = &mut self.grab else { return };
        let slack = 4.0 * self.ui_scale;
        grab.moved |= (x - grab.from.0).abs() > slack || (y - grab.from.1).abs() > slack;
        if grab.moved {
            self.hud.held = true;
            self.hud.move_panel(room, self.ui_scale, x - grab.offset.0, y - grab.offset.1);
        }
    }

    /// Sol tuş bırakıldı. Panel taşındıysa `true` döner: yeni yeri kaydedilmelidir.
    pub fn release_panel(&mut self) -> bool {
        self.hud.held = false;
        self.grab.take().is_some_and(|g| g.moved)
    }

    /// Panel şu an fareyle tutuluyor mu?
    pub fn holds_panel(&self) -> bool {
        self.grab.is_some()
    }

    /// Ekran görüntüsü için: ilk veriyi bekler, sonra balıklar yerleşsin diye zamanı ileri sarar.
    pub fn warm_up(&mut self, seconds: f32) {
        if let Source::Real { rx, .. } = &self.source {
            if let Ok(snap) = rx.recv_timeout(Duration::from_secs(6)) {
                self.apply(snap);
            }
        } else if let Source::Demo { acc, .. } = &mut self.source {
            *acc = 10.0;
        }
        let steps = (seconds * 30.0) as u32;
        for _ in 0..steps {
            self.tick(1.0 / 30.0);
        }
    }

    /// Karenin çizim verisini hazırlar. `clean`: panel, kartlar ve bildirimler olmadan.
    fn build(&mut self, clean: bool) -> Globals {
        let (ow, oh) = self.out_size();
        let (iw, ih) = self.renderer.size();
        let cam = self.camera();
        let hour = self.hour();
        let look = scene::look_for(hour, self.world.turbidity(), self.place);
        // Gölgelendiriciler tek duyarlıklı çalışır; zaman, duyarlığın yettiği bir aralıkta sarılır.
        let shader_time = (self.time % SHADER_TIME_WRAP) as f32;
        let globals = scene::globals(&cam, &look, shader_time, self.world.current(), (self.drift % 4096.0) as f32, iw, ih);
        self.lists = self.world.fish_instances();
        self.bubbles = self.world.bubble_instances();
        self.painter.begin();
        let view = hud::View {
            world: &self.world,
            cam: &cam,
            w: ow as f32,
            h: oh as f32,
            area: self.hud_rect(ow, oh),
            room: self.hud_room(ow, oh),
            scale: self.ui_scale,
            cursor: self.cursor,
            bright: self.place.bright(),
            hour,
            tod: self.tod_name(),
            demo: matches!(self.source, Source::Demo { .. }),
            wallpaper: self.wallpaper,
            keys: self.wallpaper_keys,
        };
        if clean {
            self.hud.draw_clean(&mut self.painter, &view);
        } else {
            self.hud.draw(&mut self.painter, &mut self.flags, &view);
        }
        for (cell, px) in self.flags.pending.drain(..) {
            self.renderer.write_flag_cell(&self.gpu, cell, &px);
        }
        globals
    }

    pub fn render(&mut self, view: &wgpu::TextureView) {
        let globals = self.build(false);
        let frame = Frame { globals, fish: &self.lists, bubbles: &self.bubbles };
        self.renderer.render(&self.gpu, &frame, Some(&mut self.painter), view);
    }

    /// Geçerli kareyi, ekranda göründüğü gibi, ekran dışında çizip RGBA piksel olarak verir.
    pub fn shot(&mut self) -> (u32, u32, Vec<u8>) {
        self.capture(false)
    }

    /// Kaydedilecek görüntü: panel, bilgi kartı, bildirimler, yardım satırı ve imlecin altındaki
    /// balığın vurgusu olmadan. Ad etiketleri kullanıcının seçtiği gibi kalır.
    pub fn clean_shot(&mut self) -> (u32, u32, Vec<u8>) {
        self.world.clear_hover();
        self.capture(true)
    }

    fn capture(&mut self, clean: bool) -> (u32, u32, Vec<u8>) {
        let globals = self.build(clean);
        let frame = Frame { globals, fish: &self.lists, bubbles: &self.bubbles };
        let img = self.renderer.render_to_image(&self.gpu, &frame, Some(&mut self.painter));
        let (w, h) = self.renderer.out_size();
        (w, h, img)
    }

    /// Sol tık yem atar, sağ tık yakındaki balıkları ürkütür.
    pub fn click(&mut self, x: f32, y: f32, right: bool) {
        // Panele yapılan tıklama akvaryuma geçmez.
        if self.hud.over_panel(Some((x, y))) {
            return;
        }
        let (w, h) = self.out_size();
        let cam = self.camera();
        let (ro, rd) = cam.ray(x, y, w as f32, h as f32);
        if rd.z.abs() < 1e-4 {
            return;
        }
        let hit = |zp: f32| ro + rd * ((zp - ro.z) / rd.z);
        if right {
            self.world.startle(hit(-1.0), 4.0);
            return;
        }
        let mut p = hit(-1.5);
        p.y = p.y.min(SURFACE_Y - 0.4).max(floor_height(p.x, p.z) + 0.6);
        self.world.feed(p);
    }
}

#[cfg(test)]
mod tests {
    use super::{scene_scale, SceneScale};

    fn run(scale: &mut SceneScale, seconds: usize, ratio: Option<f32>) {
        for _ in 0..seconds {
            scale.update(ratio);
        }
    }

    #[test]
    fn temporary_slowdown_recovers_all_steps_including_the_clamped_floor() {
        for (w, h) in [(1280, 720), (3840, 2160)] {
            let mut scale = SceneScale::new(w, h, None);
            let initial = scale.value();
            run(&mut scale, 2, Some(0.4));
            assert_eq!(scale.value(), initial);
            run(&mut scale, 30, Some(0.4));
            assert_eq!(scale.value(), 0.5);
            run(&mut scale, 60, Some(0.98));
            assert_eq!(scale.value(), initial);
        }
    }

    #[test]
    fn failed_recovery_waits_longer_and_pauses_interrupt_streaks() {
        let mut scale = SceneScale::new(1280, 720, None);
        run(&mut scale, 2, Some(0.5));
        scale.update(None);
        run(&mut scale, 2, Some(0.5));
        assert_eq!(scale.value(), 1.0);
        assert_eq!(scale.update(Some(0.5)), Some(0.82));
        for wait in [10, 20, 40, 80, 120, 120] {
            run(&mut scale, wait - 1, Some(1.0));
            assert_eq!(scale.value(), 0.82);
            assert_eq!(scale.update(Some(1.0)), Some(1.0));
            run(&mut scale, 3, Some(0.6));
        }
        run(&mut scale, 130, Some(1.0));
        run(&mut scale, 3, Some(0.5));
        run(&mut scale, 10, Some(1.0));
        assert_eq!(scale.value(), 1.0);
    }

    #[test]
    fn fixed_scale_never_adapts() {
        for fixed in [0.3, 0.75, 1.0] {
            let mut scale = SceneScale::new(3840, 2160, Some(fixed));
            run(&mut scale, 60, Some(0.2));
            assert_eq!(scale.value(), fixed);
            run(&mut scale, 60, Some(1.0));
            assert_eq!(scale.value(), fixed);
        }
    }

    #[test]
    fn scene_scale_follows_output_size_or_explicit_override() {
        assert_eq!(scene_scale(1280, 720, None), 1.0);
        assert_eq!(scene_scale(1920, 1080, None), 1.0);
        let large = scene_scale(3840, 2160, None);
        assert!((large * large * 3840.0 * 2160.0 - 2_800_000.0).abs() < 1.0);
        assert_eq!(scene_scale(3840, 2160, Some(1.0)), 1.0);
        assert_eq!(scene_scale(1280, 720, Some(0.75)), 0.75);
    }
}
