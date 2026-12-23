//! NVIDIA sürücüsünün ölçüm kitaplığı NVML; `nvidia-smi` de sayılarını buradan alır.
//!
//! Programa bağlanmaz: sürücüyle birlikte kurulur ve çalışırken açılır. Yoksa ya da kartla
//! konuşamıyorsa yalnızca denizanası çıkmaz. Yapılar ve imzalar NVIDIA'nın `nvml.h` dosyasındadır.

use std::collections::{HashMap, VecDeque};
use std::ffi::{c_char, c_int, c_uint, c_void, CStr, CString};

type Device = *mut c_void;

const SUCCESS: c_int = 0;
const NOT_SUPPORTED: c_int = 3;
const NOT_FOUND: c_int = 6;
const INSUFFICIENT_SIZE: c_int = 7;

#[repr(C)]
#[derive(Default)]
struct Utilization {
    gpu: c_uint,
    memory: c_uint,
}

#[repr(C)]
#[derive(Default)]
struct Memory {
    total: u64,
    free: u64,
    used: u64,
}

/// 510 sürücüsünden beri: sürücünün kendine ayırdığı bellek, kullanılandan ayrı verilir.
#[repr(C)]
#[derive(Default)]
struct MemoryV2 {
    version: c_uint,
    total: u64,
    reserved: u64,
    free: u64,
    used: u64,
}

const MEMORY_V2: c_uint = std::mem::size_of::<MemoryV2>() as c_uint | 2 << 24;

/// Bir sürecin kullanımı (yüzde).
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ProcessUse {
    pid: c_uint,
    /// Ölçümün anı (mikrosaniye).
    time: u64,
    /// Çizim ve hesap birimleri.
    compute: c_uint,
    memory: c_uint,
    encoder: c_uint,
    decoder: c_uint,
}

/// Programların payı bu kadar ölçümün ortalamasıdır (yaklaşık 6 saniye).
///
/// Sürücü her seferinde yalnızca o an yakaladığı süreçleri yazar: sürekli çizen bir program bir
/// ölçümde hiç görünmez, ötekinde kartın bütün yükünü almış görünür. Ortalama gerçek payı verir.
const AVERAGE: usize = 4;

#[derive(Clone, Copy)]
struct Api {
    init: unsafe extern "C" fn() -> c_int,
    shutdown: unsafe extern "C" fn() -> c_int,
    open: unsafe extern "C" fn(*const c_char, *mut Device) -> c_int,
    name: unsafe extern "C" fn(Device, *mut c_char, c_uint) -> c_int,
    load: unsafe extern "C" fn(Device, *mut Utilization) -> c_int,
    memory: unsafe extern "C" fn(Device, *mut Memory) -> c_int,
    // Eski sürücülerde bulunmayabilir.
    memory_v2: Option<unsafe extern "C" fn(Device, *mut MemoryV2) -> c_int>,
    programs: Option<unsafe extern "C" fn(Device, *mut ProcessUse, *mut c_uint, u64) -> c_int>,
}

/// Kitaplıktaki bir işlev. `T`, işlevin `nvml.h` dosyasındaki imzası olmalıdır.
unsafe fn symbol<T: Copy>(library: *mut c_void, name: &CStr) -> Option<T> {
    debug_assert_eq!(std::mem::size_of::<T>(), std::mem::size_of::<*mut c_void>());
    let address = libc::dlsym(library, name.as_ptr());
    (!address.is_null()).then(|| std::mem::transmute_copy(&address))
}

impl Api {
    /// Kitaplık bir kez açılır ve süreç boyunca açık kalır.
    fn load() -> Option<Api> {
        unsafe {
            let library = libc::dlopen(c"libnvidia-ml.so.1".as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
            if library.is_null() {
                return None;
            }
            Some(Api {
                init: symbol(library, c"nvmlInit_v2")?,
                shutdown: symbol(library, c"nvmlShutdown")?,
                open: symbol(library, c"nvmlDeviceGetHandleByPciBusId_v2")?,
                name: symbol(library, c"nvmlDeviceGetName")?,
                load: symbol(library, c"nvmlDeviceGetUtilizationRates")?,
                memory: symbol(library, c"nvmlDeviceGetMemoryInfo")?,
                memory_v2: symbol(library, c"nvmlDeviceGetMemoryInfo_v2"),
                programs: symbol(library, c"nvmlDeviceGetProcessUtilization"),
            })
        }
    }
}

pub struct Card {
    api: Api,
    device: Device,
    pub name: String,
    /// Kart programların payını vermiyorsa nedeni (NVML'in hata numarası).
    pub programs_error: Option<c_int>,
    /// Programların en son okunan ölçümünün anı.
    seen: u64,
    /// Son ölçümler: süreç → çizim ve hesap, kodlama, kod çözme (yüzde).
    recent: VecDeque<HashMap<u32, [u32; 3]>>,
    buffer: Vec<ProcessUse>,
}

impl Drop for Card {
    fn drop(&mut self) {
        unsafe { (self.api.shutdown)() };
    }
}

fn check(code: c_int) -> Result<(), String> {
    if code == SUCCESS {
        Ok(())
    } else {
        Err(text2!("NVML hatası {}", "NVML error {}", code))
    }
}

impl Card {
    /// PCI adresi verilen kart ("0000:01:00.0"). Öteki kartlara dokunulmaz.
    pub fn open(address: &str) -> Result<Card, String> {
        let api = Api::load().ok_or_else(|| text2!("libnvidia-ml.so.1 açılamadı", "libnvidia-ml.so.1 could not be loaded"))?;
        Card::with(api, address)
    }

    fn with(api: Api, address: &str) -> Result<Card, String> {
        let address = CString::new(address).map_err(|e| e.to_string())?;
        check(unsafe { (api.init)() })?;
        // Buradan sonra her çıkışta `Drop` kitaplığı kapatır.
        let mut card = Card { api, device: std::ptr::null_mut(), name: String::new(), programs_error: None, seen: 0, recent: VecDeque::new(), buffer: vec![ProcessUse::default(); 64] };
        check(unsafe { (api.open)(address.as_ptr(), &mut card.device) })?;
        let mut name = [0u8; 97];
        if unsafe { (api.name)(card.device, name.as_mut_ptr().cast(), 96) } == SUCCESS {
            card.name = CStr::from_bytes_until_nul(&name).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        }
        card.programs_error = card.read_programs().err();
        Ok(card)
    }

    pub fn load(&self) -> Option<f32> {
        let mut rates = Utilization::default();
        (unsafe { (self.api.load)(self.device, &mut rates) } == SUCCESS).then(|| rates.gpu.min(100) as f32)
    }

    /// Bellek (bayt): (kullanılan, toplam).
    pub fn memory(&self) -> Option<(u64, u64)> {
        if let Some(read) = self.api.memory_v2 {
            let mut memory = MemoryV2 { version: MEMORY_V2, ..Default::default() };
            if unsafe { read(self.device, &mut memory) } == SUCCESS {
                return Some((memory.used, memory.total));
            }
        }
        let mut memory = Memory::default();
        (unsafe { (self.api.memory)(self.device, &mut memory) } == SUCCESS).then_some((memory.used, memory.total))
    }

    /// Kartı kullanan süreçler: süreç → (motor, yüzde).
    pub fn programs(&mut self) -> HashMap<u32, Vec<(u32, f32)>> {
        let count = if self.programs_error.is_none() { self.read_programs().unwrap_or(0) } else { 0 };
        let mut latest = HashMap::<u32, ProcessUse>::new();
        for sample in &self.buffer[..count] {
            // Sürücü araya eski ve anlamsız (yüzde yüzü aşan) kayıtlar da koyabiliyor.
            let sane = sample.pid != 0 && sample.time > self.seen && sample.compute.max(sample.encoder).max(sample.decoder) <= 100;
            if sane && latest.get(&sample.pid).is_none_or(|known| known.time < sample.time) {
                latest.insert(sample.pid, *sample);
            }
        }
        self.seen = latest.values().map(|s| s.time).fold(self.seen, u64::max);
        self.recent.push_front(latest.into_iter().map(|(pid, s)| (pid, [s.compute, s.encoder, s.decoder])).collect());
        self.recent.truncate(AVERAGE);

        let mut total = HashMap::<u32, [u32; 3]>::new();
        for (pid, shares) in self.recent.iter().flatten() {
            total.entry(*pid).or_default().iter_mut().zip(shares).for_each(|(sum, share)| *sum += share);
        }
        let samples = self.recent.len() as f32;
        total.into_iter().map(|(pid, sums)| (pid, (0..).zip(sums).filter(|(_, sum)| *sum > 0).map(|(engine, sum)| (engine, sum as f32 / samples)).collect())).collect()
    }

    /// Kayıtları arabelleğe okur ve sayısını verir.
    fn read_programs(&mut self) -> Result<usize, c_int> {
        let read = self.api.programs.ok_or(NOT_SUPPORTED)?;
        for _ in 0..3 {
            let mut count = self.buffer.len() as c_uint;
            match unsafe { read(self.device, self.buffer.as_mut_ptr(), &mut count, self.seen) } {
                SUCCESS => return Ok((count as usize).min(self.buffer.len())),
                // Son okumadan beri kartı kimse kullanmamış.
                NOT_FOUND => return Ok(0),
                INSUFFICIENT_SIZE => self.buffer.resize((count as usize).clamp(self.buffer.len(), 4096) + 64, ProcessUse::default()),
                error => return Err(error),
            }
        }
        Err(INSUFFICIENT_SIZE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::mem::{offset_of, size_of};

    // Sürücünün yerine geçen kart; durumu her sınamanın başında `driver` ile sıfırlanır.
    thread_local! {
        static OPEN: Cell<i32> = const { Cell::new(0) };
        static RECORDS: RefCell<Vec<ProcessUse>> = const { RefCell::new(Vec::new()) };
        static PROGRAMS: Cell<c_int> = const { Cell::new(SUCCESS) };
    }

    unsafe extern "C" fn init() -> c_int {
        OPEN.set(OPEN.get() + 1);
        SUCCESS
    }
    unsafe extern "C" fn shutdown() -> c_int {
        OPEN.set(OPEN.get() - 1);
        SUCCESS
    }
    unsafe extern "C" fn open(address: *const c_char, device: *mut Device) -> c_int {
        if CStr::from_ptr(address) != c"0000:01:00.0" {
            return NOT_FOUND;
        }
        *device = 0x1070 as Device;
        SUCCESS
    }
    unsafe extern "C" fn name(_: Device, out: *mut c_char, length: c_uint) -> c_int {
        let text = c"NVIDIA GeForce GTX 1070 Ti".to_bytes_with_nul();
        assert!(length as usize >= text.len());
        std::ptr::copy_nonoverlapping(text.as_ptr().cast(), out, text.len());
        SUCCESS
    }
    unsafe extern "C" fn load(device: Device, out: *mut Utilization) -> c_int {
        assert_eq!(device, 0x1070 as Device);
        *out = Utilization { gpu: 42, memory: 7 };
        SUCCESS
    }
    unsafe extern "C" fn memory(_: Device, out: *mut Memory) -> c_int {
        *out = Memory { total: 8 << 30, free: 5 << 30, used: 3 << 30 };
        SUCCESS
    }
    unsafe extern "C" fn memory_v2(_: Device, out: *mut MemoryV2) -> c_int {
        // Sürücü yapının sürümünü boyutundan tanır.
        if (*out).version != 0x0200_0028 {
            return 25;
        }
        *out = MemoryV2 { version: (*out).version, total: 8 << 30, reserved: 1 << 30, free: 5 << 30, used: 2 << 30 };
        SUCCESS
    }
    unsafe extern "C" fn programs(_: Device, out: *mut ProcessUse, count: *mut c_uint, since: u64) -> c_int {
        if PROGRAMS.get() != SUCCESS {
            return PROGRAMS.get();
        }
        RECORDS.with_borrow(|all| {
            // Gerçek sürücü gibi: "bu andan sonrası" süzgecinden eski kayıtlar da geçebilir.
            let found: Vec<ProcessUse> = all.iter().copied().filter(|r| r.time > since || r.pid == 666).collect();
            let room = *count as usize;
            *count = found.len() as c_uint;
            if found.is_empty() {
                return NOT_FOUND;
            }
            if room < found.len() {
                return INSUFFICIENT_SIZE;
            }
            std::ptr::copy_nonoverlapping(found.as_ptr(), out, found.len());
            SUCCESS
        })
    }

    fn driver() -> Api {
        OPEN.set(0);
        RECORDS.set(Vec::new());
        PROGRAMS.set(SUCCESS);
        Api { init, shutdown, open, name, load, memory, memory_v2: Some(memory_v2), programs: Some(programs) }
    }

    fn record(pid: u32, time: u64, compute: u32, encoder: u32, decoder: u32) -> ProcessUse {
        ProcessUse { pid, time, compute, memory: 1, encoder, decoder }
    }

    #[test]
    fn structures_match_the_drivers_header() {
        // nvml.h, 64 bit Linux.
        assert_eq!((size_of::<Utilization>(), size_of::<Memory>(), size_of::<MemoryV2>(), size_of::<ProcessUse>()), (8, 24, 40, 32));
        assert_eq!((offset_of!(Memory, used), offset_of!(MemoryV2, total), offset_of!(MemoryV2, used)), (16, 8, 32));
        assert_eq!((offset_of!(ProcessUse, time), offset_of!(ProcessUse, compute), offset_of!(ProcessUse, encoder), offset_of!(ProcessUse, decoder)), (8, 16, 24, 28));
        assert_eq!(MEMORY_V2, 0x0200_0028);
    }

    #[test]
    fn a_card_is_opened_read_and_closed() {
        let api = driver();
        let mut card = Card::with(api, "0000:01:00.0").unwrap();
        assert_eq!((card.name.as_str(), card.programs_error), ("NVIDIA GeForce GTX 1070 Ti", None));
        assert_eq!(card.load(), Some(42.0));
        // Sürücünün kendine ayırdığı bellek kullanılandan sayılmaz; eski sürücü onu ayırmadan verir.
        assert_eq!(card.memory(), Some((2 << 30, 8 << 30)));
        assert!(card.programs().is_empty());
        let old = Card::with(Api { memory_v2: None, programs: None, ..api }, "0000:01:00.0").unwrap();
        assert_eq!((old.memory(), old.programs_error), (Some((3 << 30, 8 << 30)), Some(NOT_SUPPORTED)));
        assert_eq!(OPEN.get(), 2);
        drop((card, old));
        assert_eq!(OPEN.get(), 0);
        // Açılamayan kart da kitaplığı açık bırakmaz.
        assert!(Card::with(api, "0000:09:00.0").is_err());
        assert_eq!(OPEN.get(), 0);
    }

    #[test]
    fn only_fresh_and_sane_records_count() {
        let mut card = Card::with(driver(), "0000:01:00.0").unwrap();
        RECORDS.set(vec![record(10, 100, 30, 0, 5), record(10, 120, 50, 0, 0), record(11, 110, 0, 20, 0), record(0, 130, 9, 9, 9), record(12, 140, 4_000_000, 0, 0)]);
        let first = card.programs();
        assert_eq!(first.len(), 2);
        // Aynı sürecin en yeni kaydı; kullanılmayan motorlar listede yer almaz.
        assert_eq!(first[&10], [(0, 50.0)]);
        assert_eq!(first[&11], [(1, 20.0)]);
        // Yeni kayıt gelmedikçe pay azalır, ortalamadan çıkınca biter.
        assert_eq!(card.programs()[&10], [(0, 25.0)]);
        (2..AVERAGE).for_each(|_| drop(card.programs()));
        assert!(card.programs().is_empty());
        // Sürücünün yeniden verdiği eski kayıt sayılmaz.
        RECORDS.with_borrow_mut(|all| all.extend([record(666, 90, 80, 0, 0), record(10, 200, 0, 0, 60)]));
        let next = card.programs();
        assert_eq!((next.len(), &next[&10][..]), (1, &[(2, 60.0 / AVERAGE as f32)][..]));
    }

    #[test]
    fn a_program_that_always_draws_does_not_flicker() {
        // Bir GTX 1070 Ti'nin (sürücü 580.196.11) art arda verdiği gerçek ölçümler; kartın yükü %15.
        const XORG: u32 = 6005;
        const KWIN: u32 = 6796;
        const AQUARIUM: u32 = 10645;
        let mut card = Card::with(driver(), "0000:01:00.0").unwrap();
        let mut shares = HashMap::new();
        for (time, seen) in [(1, vec![(KWIN, 18)]), (2, vec![(XORG, 2), (KWIN, 8), (AQUARIUM, 11)]), (3, vec![(AQUARIUM, 25)])] {
            RECORDS.set(seen.into_iter().map(|(pid, load)| record(pid, time, load, 0, 0)).collect());
            shares = card.programs();
        }
        let share = |pid| shares[&pid][0].1;
        assert_eq!((share(AQUARIUM), share(KWIN)), (12.0, 26.0 / 3.0));
        assert!((share(XORG) - 0.67).abs() < 0.01);
    }

    #[test]
    fn the_buffer_grows_with_the_number_of_programs() {
        let mut card = Card::with(driver(), "0000:01:00.0").unwrap();
        RECORDS.set((1..=300).map(|pid| record(pid, 100, 1, 0, 0)).collect());
        assert_eq!(card.programs().len(), 300);
    }

    #[test]
    fn a_card_without_use_per_program_still_gives_load_and_memory() {
        let api = driver();
        PROGRAMS.set(NOT_SUPPORTED);
        let mut card = Card::with(api, "0000:01:00.0").unwrap();
        assert_eq!(card.programs_error, Some(NOT_SUPPORTED));
        assert!(card.programs().is_empty());
        assert!(card.load().is_some() && card.memory().is_some());
    }
}
