//! Ekranın yenileme anlarına göre zamanlama.
//!
//! Saniyede 30 kare gibi bir sınır yalnızca zamanlayıcıyla tutulursa kareler ekranın yenileme
//! anlarına göre kayar: bazı kareler bir, bazıları üç yenileme boyunca ekranda kalır ve yavaş,
//! düzgün hareket (süzülen bir balina) takılıyormuş gibi görünür. Bunun yerine yenilemeler
//! sayılır: her kare tam olarak aynı sayıda yenileme boyunca gösterilir.

#[cfg(any(windows, target_os = "macos"))]
use std::sync::atomic::AtomicBool;
#[cfg(any(windows, target_os = "macos", test))]
use std::sync::atomic::{AtomicU32, Ordering};
#[cfg(any(windows, test))]
use std::sync::Arc;
#[cfg(windows)]
use std::time::{Duration, Instant};

#[cfg(windows)]
use windows_sys::Win32::Graphics::Dwm::{DwmFlush, DwmGetCompositionTimingInfo, DWM_TIMING_INFO};
#[cfg(windows)]
use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

/// Yüksek duyarlıklı sayaç.
#[cfg(windows)]
pub fn qpc() -> i64 {
    let mut v = 0i64;
    unsafe { QueryPerformanceCounter(&mut v) };
    v
}

#[cfg(target_os = "macos")]
pub fn qpc() -> i64 {
    unsafe { super::macos_ffi::pa_qpc_ns() }
}

/// Linux: uygulamanın açılışından beri geçen süre, nanosaniye.
#[cfg(target_os = "linux")]
pub fn qpc() -> i64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_nanos() as i64
}

/// Sayacın bir saniyedeki adım sayısı.
#[cfg(windows)]
pub fn qpc_frequency() -> i64 {
    let mut v = 0i64;
    unsafe { QueryPerformanceFrequency(&mut v) };
    v.max(1)
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub fn qpc_frequency() -> i64 {
    1_000_000_000
}

#[cfg_attr(target_os = "linux", allow(dead_code))]
pub struct Timing {
    /// Bileştiricinin bildirdiği son yenileme anı (sayaç adımı).
    pub vblank: i64,
    /// İki yenileme arasındaki süre (sayaç adımı).
    pub period: i64,
    pub hz: f32,
}

/// Masaüstü bileştiricisinin (DWM) zamanlaması; alınamazsa `None`.
#[cfg(windows)]
pub fn timing() -> Option<Timing> {
    let mut info: DWM_TIMING_INFO = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<DWM_TIMING_INFO>() as u32;
    if unsafe { DwmGetCompositionTimingInfo(std::ptr::null_mut(), &mut info) } < 0 {
        return None;
    }
    // Yapı sıkıştırılmış olduğundan alanlar önce yerel değişkenlere kopyalanır.
    let (period, vblank, rate) = ({ info.qpcRefreshPeriod } as i64, { info.qpcVBlank } as i64, { info.rateRefresh });
    if period <= 0 {
        return None;
    }
    let hz = if rate.uiDenominator > 0 && rate.uiNumerator > 0 { rate.uiNumerator as f32 / rate.uiDenominator as f32 } else { qpc_frequency() as f32 / period as f32 };
    Some(Timing { vblank, period, hz })
}

#[cfg(target_os = "macos")]
static LAST_VBLANK_NS: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

#[cfg(target_os = "macos")]
pub fn timing() -> Option<Timing> {
    let (mut hz, mut period) = (0.0f64, 0i64);
    if unsafe { super::macos_ffi::pa_vsync_timing(&mut hz, &mut period) } == 0 || period <= 0 {
        return None;
    }
    let last = LAST_VBLANK_NS.load(Ordering::Relaxed);
    let vblank = if last > 0 { last } else { qpc() };
    Some(Timing { vblank, period, hz: hz as f32 })
}

/// Linux'ta bileştiricilerin (X11 ve Wayland'in her biri ayrı) yenileme anlarını bildiren ortak
/// bir arayüzü yoktur: zamanlama bilinmez ve kare sınırı zamanlayıcıyla tutulur.
#[cfg(target_os = "linux")]
pub fn timing() -> Option<Timing> {
    None
}

/// Saniyedeki kare sınırı için kaç yenilemede bir kare çizileceği (60 Hz ekranda 30 kare → 2).
///
/// Sınır aşılmaz: 144 Hz ekranda 30 kare istenirse 5 yenilemede bir (28,8 kare) çizilir. Ekranın
/// hızı sınıra hiç uymuyorsa (60 Hz ekranda 45 kare) `None` döner ve zamanlayıcı kullanılır.
pub fn divisor(refresh_hz: f32, target_fps: f32) -> Option<u32> {
    if !(refresh_hz >= 20.0 && refresh_hz <= 1000.0) || !(target_fps >= 1.0) {
        return None;
    }
    // Sınırı %5'ten çok aşmayan en küçük bölen (59,94 Hz ekran 60 sayılsın diye pay bırakılır).
    let k = (refresh_hz / (target_fps * 1.05)).ceil().max(1.0);
    let actual = refresh_hz / k;
    if actual >= target_fps * 0.7 {
        Some(k as u32)
    } else {
        None
    }
}

/// Kare hızı hedefin altına inmesin diye kaç yenilemede bir kare çizileceği (144 Hz ekranda
/// 60 kare → 2, yani 72 kare).
///
/// `divisor` sınırı aşmadığı için aynı hedefi 144 Hz ekranda 48, 100 Hz ekranda 50 kareye indirir.
/// Ekran hedeften yavaşsa her yenilemede bir kare çizilir.
pub fn divisor_at_least(refresh_hz: f32, target_fps: f32) -> Option<u32> {
    if !(refresh_hz >= 20.0 && refresh_hz <= 1000.0) || !(target_fps >= 1.0) {
        return None;
    }
    // Hedefin %5'ten çok altına inmeyen en büyük bölen (119,88 Hz ekran 120 sayılsın diye pay bırakılır).
    Some((refresh_hz / (target_fps * 0.95)).floor().max(1.0) as u32)
}

#[cfg(windows)]
struct Shared {
    /// Kaç yenilemede bir haber verileceği; 0 ise durur.
    step: AtomicU32,
    /// Haber verildi, henüz işlenmedi (üst üste yığılmasın).
    pending: AtomicBool,
    /// Bileştirici bekletiyor mu? Ekran kapalıyken ya da oturum kilitliyken bekleme hemen döner.
    healthy: AtomicBool,
    quit: AtomicBool,
    /// Ekranın yenileme hızı (binde bir Hz); bilinmiyorsa 0.
    millihertz: AtomicU32,
}

/// Ekranın yenilemelerini sayıp her `step` yenilemede bir haber veren yardımcı iş parçacığı.
///
/// Bekleme (`DwmFlush`) olay döngüsünü tıkamasın diye ayrı iş parçacığında yapılır; döngü,
/// haber gelmezse kendi zamanlayıcısıyla devam eder.
#[cfg(windows)]
pub struct Ticker {
    shared: Arc<Shared>,
    thread: std::thread::Thread,
}

#[cfg(windows)]
impl Ticker {
    pub fn spawn(wake: impl Fn() + Send + 'static) -> Option<Ticker> {
        let first = timing()?;
        let shared = Arc::new(Shared {
            step: AtomicU32::new(0),
            pending: AtomicBool::new(false),
            healthy: AtomicBool::new(true),
            quit: AtomicBool::new(false),
            millihertz: AtomicU32::new((first.hz * 1000.0) as u32),
        });
        let inner = shared.clone();
        let handle = std::thread::Builder::new().name("vsync".into()).spawn(move || run(&inner, wake)).ok()?;
        Some(Ticker { shared, thread: handle.thread().clone() })
    }

    /// Kaç yenilemede bir haber verilsin? 0: durdur.
    pub fn set_step(&self, step: u32) {
        if self.shared.step.swap(step, Ordering::Relaxed) != step {
            self.thread.unpark();
        }
    }

    pub fn hz(&self) -> Option<f32> {
        match self.shared.millihertz.load(Ordering::Relaxed) {
            0 => None,
            m => Some(m as f32 / 1000.0),
        }
    }

    pub fn healthy(&self) -> bool {
        self.shared.healthy.load(Ordering::Relaxed)
    }

    /// Haber alındı: bir sonraki haber yeniden gönderilebilir.
    pub fn ack(&self) {
        self.shared.pending.store(false, Ordering::Relaxed);
    }
}

#[cfg(windows)]
impl Drop for Ticker {
    fn drop(&mut self) {
        self.shared.quit.store(true, Ordering::Relaxed);
        self.thread.unpark();
    }
}

#[cfg(windows)]
fn run(shared: &Shared, wake: impl Fn()) {
    let mut count = 0u32;
    // Önceki beklemenin dönüş anı (yalnızca art arda yapılan beklemeler için).
    let mut last: Option<Instant> = None;
    let mut hz_read: Option<Instant> = None;
    let (mut bad_run, mut good_run) = (0u32, 0u32);
    while !shared.quit.load(Ordering::Relaxed) {
        // Yenileme hızı saniyede bir yeniden okunur: ekran ayarı değişmiş olabilir. Dururken de
        // okunur: yeniden sayıp saymayacağına bu hıza bakılarak karar verilir.
        if hz_read.map(|t| t.elapsed() > Duration::from_secs(1)).unwrap_or(true) {
            hz_read = Some(Instant::now());
            shared.millihertz.store(timing().map(|t| (t.hz * 1000.0) as u32).unwrap_or(0), Ordering::Relaxed);
        }
        let step = shared.step.load(Ordering::Relaxed);
        if step == 0 {
            count = 0;
            last = None;
            std::thread::park_timeout(Duration::from_millis(500));
            continue;
        }
        let period = match shared.millihertz.load(Ordering::Relaxed) {
            0 => 1.0 / 60.0,
            m => 1000.0 / m as f32,
        };
        let ok = unsafe { DwmFlush() } >= 0;
        let now = Instant::now();
        let gap = last.map(|t| now.duration_since(t).as_secs_f32());
        last = Some(now);
        let healthy = shared.healthy.load(Ordering::Relaxed);
        // DwmFlush hemen dönebilir ya da ekranın bildirdiğinden çok daha seyrek uyanabilir.
        // İkisi de sürerse kare hızını zamanlayıcı yönetsin.
        let bad = !ok || gap.is_some_and(|g| g < period * 0.3 || g > period * 2.5);
        if bad {
            good_run = 0;
            bad_run += 1;
            if bad_run >= 3 || !healthy {
                shared.healthy.store(false, Ordering::Relaxed);
                // Boşa dönme: bir süre sonra yeniden yokla.
                last = None;
                std::thread::sleep(Duration::from_millis(250));
            }
            continue;
        }
        if gap.is_some() {
            bad_run = 0;
            good_run += 1;
        }
        if !healthy {
            if good_run >= 4 {
                shared.healthy.store(true, Ordering::Relaxed);
            }
            continue;
        }
        count += 1;
        if count >= step {
            count = 0;
            if !shared.pending.swap(true, Ordering::Relaxed) {
                wake();
            }
        }
    }
}

#[cfg(target_os = "macos")]
struct MacTickerCtx {
    step: AtomicU32,
    count: AtomicU32,
    pending: AtomicBool,
    millihertz: AtomicU32,
    wake: std::sync::Mutex<Box<dyn Fn() + Send>>,
}

#[cfg(target_os = "macos")]
pub struct Ticker {
    dl: *mut std::ffi::c_void,
    ctx: *mut MacTickerCtx,
    lock: std::sync::Mutex<()>,
}

#[cfg(target_os = "macos")]
unsafe impl Send for Ticker {}

#[cfg(target_os = "macos")]
impl Ticker {
    pub fn spawn(wake: impl Fn() + Send + 'static) -> Option<Ticker> {
        let first = timing()?;
        let ctx = Box::into_raw(Box::new(MacTickerCtx {
            step: AtomicU32::new(0),
            count: AtomicU32::new(0),
            pending: AtomicBool::new(false),
            millihertz: AtomicU32::new((first.hz * 1000.0) as u32),
            wake: std::sync::Mutex::new(Box::new(wake)),
        }));
        unsafe extern "C" fn on_vblank(ctx: *mut std::ffi::c_void, vblank_ns: i64, _period_ns: i64, hz: f64) {
            let st = &*(ctx as *const MacTickerCtx);
            LAST_VBLANK_NS.store(vblank_ns, Ordering::Relaxed);
            if hz >= 20.0 && hz <= 1000.0 {
                st.millihertz.store((hz * 1000.0).round() as u32, Ordering::Relaxed);
            }
            let step = st.step.load(Ordering::Relaxed);
            if step == 0 {
                return;
            }
            let next = st.count.fetch_add(1, Ordering::Relaxed) + 1;
            if next >= step {
                st.count.store(0, Ordering::Relaxed);
                if !st.pending.swap(true, Ordering::Relaxed) {
                    if let Ok(w) = st.wake.lock() {
                        w();
                    }
                }
            }
        }
        let dl = unsafe { super::macos_ffi::pa_display_link_create(on_vblank, ctx as *mut std::ffi::c_void) };
        if dl.is_null() {
            unsafe { drop(Box::from_raw(ctx)) };
            return None;
        }
        Some(Ticker { dl, ctx, lock: std::sync::Mutex::new(()) })
    }

    pub fn set_step(&self, step: u32) {
        let _g = self.lock.lock();
        let ctx = unsafe { &*self.ctx };
        let prev = ctx.step.swap(step, Ordering::Relaxed);
        if prev != step {
            if step == 0 {
                ctx.count.store(0, Ordering::Relaxed);
                unsafe { super::macos_ffi::pa_display_link_set_running(self.dl, 0) };
            } else if prev == 0 {
                ctx.count.store(0, Ordering::Relaxed);
                unsafe { super::macos_ffi::pa_display_link_set_running(self.dl, 1) };
            }
        }
    }

    pub fn hz(&self) -> Option<f32> {
        let ctx = unsafe { &*self.ctx };
        match ctx.millihertz.load(Ordering::Relaxed) {
            0 => None,
            m => Some(m as f32 / 1000.0),
        }
    }

    pub fn healthy(&self) -> bool {
        true
    }

    pub fn ack(&self) {
        let ctx = unsafe { &*self.ctx };
        ctx.pending.store(false, Ordering::Relaxed);
    }
}

#[cfg(target_os = "macos")]
impl Drop for Ticker {
    fn drop(&mut self) {
        unsafe {
            super::macos_ffi::pa_display_link_destroy(self.dl);
            drop(Box::from_raw(self.ctx));
        }
    }
}

/// Linux'ta yenileme sayacı yoktur (bkz. `timing`): `spawn` hep `None` döner ve olay döngüsü
/// kareleri zamanlayıcıyla başlatır.
#[cfg(target_os = "linux")]
pub struct Ticker;

#[cfg(target_os = "linux")]
#[allow(dead_code)]
impl Ticker {
    pub fn spawn(_wake: impl Fn() + Send + 'static) -> Option<Ticker> {
        None
    }

    pub fn set_step(&self, _step: u32) {}

    pub fn hz(&self) -> Option<f32> {
        None
    }

    pub fn healthy(&self) -> bool {
        false
    }

    pub fn ack(&self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_caps_lock_to_a_whole_number_of_refreshes() {
        assert_eq!(divisor(60.0, 30.0), Some(2));
        assert_eq!(divisor(59.94, 30.0), Some(2));
        assert_eq!(divisor(59.94, 60.0), Some(1));
        assert_eq!(divisor(60.0, 60.0), Some(1));
        assert_eq!(divisor(120.0, 30.0), Some(4));
        assert_eq!(divisor(60.0, 20.0), Some(3));
        // Sınır aşılmaz: tam bölmeyen hızlarda bir alttaki tam bölüme inilir.
        assert_eq!(divisor(144.0, 30.0), Some(5)); // 28,8 kare
        assert_eq!(divisor(165.0, 30.0), Some(6)); // 27,5 kare
        assert_eq!(divisor(75.0, 30.0), Some(3)); // 25 kare
        assert_eq!(divisor(50.0, 30.0), Some(2)); // 25 kare
        // Ekran hızı sınıra hiç uymuyorsa zamanlayıcıya dönülür.
        assert_eq!(divisor(60.0, 45.0), None);
        assert_eq!(divisor(60.0, 50.0), None);
        assert_eq!(divisor(0.0, 30.0), None);
        assert_eq!(divisor(f32::NAN, 30.0), None);
        assert_eq!(divisor(60.0, 0.0), None);
    }

    #[test]
    fn a_smoothness_target_never_falls_below_itself_on_fast_displays() {
        // (ekranın yenileme hızı, kaç yenilemede bir kare)
        let steps = [
            (50.0, 1), // ekran yetmiyor: 50 kare
            (59.94, 1),
            (60.0, 1),
            (75.0, 1),
            (90.0, 1),
            (100.0, 1),
            (119.88, 2),
            (120.0, 2),
            (143.86, 2), // 72 kare
            (144.0, 2),
            (165.0, 2), // 82,5 kare
            (180.0, 3),
            (240.0, 4),
            (360.0, 6),
        ];
        for (hz, k) in steps {
            assert_eq!(divisor_at_least(hz, 60.0), Some(k), "{hz} Hz");
        }
        // Yaygın bütün hızlarda: ya en az 57 kare ya da ekranın kendi hızı; gereğinden çoğu da çizilmez.
        for hz in 20..=1000 {
            let hz = hz as f32;
            let k = divisor_at_least(hz, 60.0).unwrap() as f32;
            assert!(hz / k >= 57.0 || k == 1.0, "{hz} Hz: {} kare", hz / k);
            assert!(hz / (k + 1.0) < 57.0, "{hz} Hz: {} kare yeterdi", hz / (k + 1.0));
        }
        assert_eq!(divisor_at_least(0.0, 60.0), None);
        assert_eq!(divisor_at_least(f32::NAN, 60.0), None);
        assert_eq!(divisor_at_least(60.0, 0.0), None);
    }

    #[test]
    fn compositor_timing_is_plausible() {
        // Oturumda bir ekran varsa yenileme hızı 20-1000 Hz arasında olmalı.
        if let Some(t) = timing() {
            assert!(t.hz > 20.0 && t.hz < 1000.0, "yenileme hızı {}", t.hz);
            assert!(t.period > 0);
            let seconds = t.period as f64 / qpc_frequency() as f64;
            assert!((seconds - 1.0 / t.hz as f64).abs() < 0.002, "süre {seconds} sn, hız {} Hz", t.hz);
        }
    }

    #[test]
    fn ticker_reports_every_nth_refresh() {
        use std::time::{Duration, Instant};
        // CI'ın sanal makinelerinde gerçek bir ekran yoktur ve bileştirici, bildirdiği yenileme
        // hızında çalışmaz: GitHub'ın Windows makinesi 64 Hz bildirdi, ama 1,5 saniyede beklenen
        // 48 haber yerine 31 geldi. Bu sınama gerçek ekranı olan bilgisayarlar içindir.
        if std::env::var_os("CI").is_some() {
            return;
        }
        // Bileştirici yoksa (ekransız oturum) sınanacak bir şey de yoktur.
        let hits = Arc::new(AtomicU32::new(0));
        let seen = hits.clone();
        let Some(ticker) = Ticker::spawn(move || {
            seen.fetch_add(1, Ordering::Relaxed);
        }) else {
            return;
        };
        let Some(hz) = ticker.hz() else { return };
        ticker.set_step(2);
        let started = Instant::now();
        // Haberler işlendikçe onaylanır; yoksa yenisi gönderilmez.
        while started.elapsed() < Duration::from_millis(1500) {
            ticker.ack();
            std::thread::sleep(Duration::from_millis(2));
        }
        let got = hits.load(Ordering::Relaxed) as f32;
        if !ticker.healthy() {
            return;
        }
        let expected = hz / 2.0 * 1.5;
        assert!(got > expected * 0.8 && got < expected * 1.2, "{got} haber geldi, beklenen yaklaşık {expected}");
        // Durdurulunca haber gelmez.
        ticker.set_step(0);
        std::thread::sleep(Duration::from_millis(100));
        ticker.ack();
        let before = hits.load(Ordering::Relaxed);
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(hits.load(Ordering::Relaxed), before);
    }
}
