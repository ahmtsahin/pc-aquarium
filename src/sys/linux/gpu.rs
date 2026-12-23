//! Ekran kartının yükü, belleği ve onu kullanan programlar.
//!
//! * NVIDIA: sürücünün kendi ölçüm kitaplığı (bkz. `nvml`).
//! * AMD: `amdgpu` sürücüsünün dosyaları. Programların payı, açık tuttukları ekran kartı
//!   dosyalarının `/proc/<süreç>/fdinfo` kayıtlarından hesaplanır; başka kullanıcıların
//!   süreçlerinin kayıtları okunamaz.
//!
//! Intel'in sürücüsü kartın toplam yükünü vermez: orada denizanası çıkmaz.

use super::super::{GpuSample, GpuStats};
use super::nvml;
use crate::util::hash_str;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

pub struct Monitor {
    name: String,
    /// Kartın sistemdeki klasörü (`/sys/bus/pci/devices/<adres>`).
    device: PathBuf,
    /// Kartın kendi belleği (bayt): izlenecek kart buna göre seçilir.
    dedicated: u64,
    /// İşlemciyle bir arada olan kart, sistem belleğini de kullanır.
    shared: bool,
    source: Source,
}

enum Source {
    Nvidia(nvml::Card),
    Amd(Clients),
}

/// Sistemin tek satırlık dosyası.
fn read(folder: &Path, file: &str) -> Option<String> {
    std::fs::read_to_string(folder.join(file)).ok().map(|text| text.trim().to_string())
}

fn read_number(folder: &Path, file: &str) -> Option<u64> {
    let text = read(folder, file)?;
    match text.strip_prefix("0x") {
        Some(hex) => u64::from_str_radix(hex, 16).ok(),
        None => text.parse().ok(),
    }
}

/// Adı sayı olan girdiler: `/proc` içinde süreçler, `fd` içinde açık dosyalar.
fn numbers(folder: &Path) -> Vec<u32> {
    let mut found: Vec<u32> = std::fs::read_dir(folder).into_iter().flatten().flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).collect();
    found.sort_unstable();
    found
}

fn mb(bytes: u64) -> f32 {
    bytes as f32 / 1048576.0
}

/// Kullanılmadığı için kapatılmış kart (iki kartlı dizüstüler). Ölçmek onu uyandırır.
fn asleep(device: &Path) -> bool {
    read(device, "power/runtime_status").is_some_and(|s| s.starts_with("suspend"))
}

/// İşlemciyle bir arada olan AMD kartı mı? Kuzey köprüsünün gerilimi yalnızca onlarda ölçülür.
fn integrated(device: &Path) -> bool {
    std::fs::read_dir(device.join("hwmon")).into_iter().flatten().flatten().any(|h| read(&h.path(), "in1_label").is_some_and(|l| l == "vddnb"))
}

/// AMD kartının satış adı, Mesa'nın da kullandığı listeden (libdrm).
fn amd_name(root: &Path, device: &Path) -> Option<String> {
    let wanted = (read_number(device, "device")?, read_number(device, "revision")?);
    let list = std::fs::read_to_string(root.join("usr/share/libdrm/amdgpu.ids")).ok()?;
    list.lines().find_map(|line| {
        let mut fields = line.splitn(3, ',').map(str::trim);
        let mut id = || u64::from_str_radix(fields.next()?, 16).ok();
        let found = (id()?, id()?);
        fields.next().filter(|_| found == wanted).map(str::to_string)
    })
}

impl Monitor {
    pub fn new() -> Option<Monitor> {
        let monitor = Monitor::find(Path::new("/"))?;
        let missing = match &monitor.source {
            Source::Nvidia(card) => card.programs_error.map(|e| text2!(" (programların payı yok: NVML hatası {})", " (no use per program: NVML error {})", e)),
            Source::Amd(_) => None,
        };
        note!("denizanası: {}{}", "jellyfish: {}{}", monitor.name, missing.unwrap_or_default());
        Some(monitor)
    }

    /// Birden çok kart varsa kendi belleği en çok olan izlenir.
    fn find(root: &Path) -> Option<Monitor> {
        let devices = std::fs::read_dir(root.join("sys/bus/pci/devices")).ok()?;
        devices.flatten().filter_map(|d| Monitor::open(root, d.path())).max_by_key(|m| m.dedicated)
    }

    fn open(root: &Path, device: PathBuf) -> Option<Monitor> {
        // PCI'da 0x03 ile başlayan sınıf: ekran kartları.
        if !read(&device, "class")?.starts_with("0x03") {
            return None;
        }
        let address = device.file_name()?.to_str()?.to_string();
        match read_number(&device, "vendor")? {
            0x10de if !asleep(&device) => match nvml::Card::open(&address) {
                Ok(card) => Some(Monitor { name: card.name.clone(), dedicated: card.memory().map_or(0, |m| m.1), shared: false, source: Source::Nvidia(card), device }),
                Err(why) => {
                    note!("NVIDIA kartı ölçülemiyor: {}", "cannot read the NVIDIA card: {}", why);
                    None
                }
            },
            0x1002 => {
                let dedicated = read_number(&device, "mem_info_vram_total")?;
                let name = amd_name(root, &device).unwrap_or_else(|| "AMD Radeon".to_string());
                Some(Monitor { name, dedicated, shared: integrated(&device), source: Source::Amd(Clients::new(root, address)), device })
            }
            _ => None,
        }
    }

    pub fn sample(&mut self) -> Option<GpuSample> {
        let mut stats = GpuStats { name: self.name.clone(), shared: self.shared, total_mb: mb(self.dedicated), ..Default::default() };
        let mut by_pid = HashMap::new();
        if asleep(&self.device) {
            // Uyuyan kartın ne işi vardır ne de belleğinde bir şey.
            (stats.load, stats.used_mb) = (Some(0.0), Some(0.0));
            return Some(GpuSample { stats, by_pid });
        }
        match &mut self.source {
            Source::Nvidia(card) => {
                stats.load = card.load();
                stats.used_mb = card.memory().map(|m| mb(m.0));
                by_pid = card.programs();
            }
            Source::Amd(clients) => {
                stats.load = read_number(&self.device, "gpu_busy_percent").map(|v| v.min(100) as f32);
                let mut used = read_number(&self.device, "mem_info_vram_used");
                if self.shared {
                    used = used.zip(read_number(&self.device, "mem_info_gtt_used")).map(|(own, system)| own + system);
                    stats.total_mb += mb(read_number(&self.device, "mem_info_gtt_total").unwrap_or(0));
                }
                stats.used_mb = used.map(mb);
                by_pid = clients.sample(Instant::now());
            }
        }
        (stats.load.is_some() || stats.used_mb.is_some()).then_some(GpuSample { stats, by_pid })
    }
}

/// Bir sürecin açık dosyaları bu kadar ölçümde bir yeniden taranır (yaklaşık 48 saniye).
const SCAN_EVERY: u32 = 32;
/// Yeni açılan süreç ilk ölçümlerinde her seferinde taranır: kartı açılışından az sonra kullanmaya başlar.
const SCAN_NEW: u32 = 8;

/// AMD kartını kullanan programlar.
///
/// Çekirdek, kartın açık tutulan her dosyası için o programın motorlarda harcadığı süreyi verir;
/// pay, iki ölçüm arasındaki farktır. Bütün süreçlerin açık dosyalarını taramak pahalı olduğundan
/// bulunan dosyalar saklanır ve her ölçümde eski süreçlerin yalnızca bir bölümü yeniden taranır.
struct Clients {
    proc: PathBuf,
    /// Kartın PCI adresi.
    card: String,
    /// Süreç → ekran kartı dosyalarının numaraları ve her ölçümde taranacağı kaç ölçüm kaldığı.
    files: HashMap<u32, (Vec<u32>, u32)>,
    /// (kayıt, motor) → harcanan süre (ns).
    spent: HashMap<(u64, u32), u64>,
    last: Option<Instant>,
    round: u32,
}

/// Bir dosyanın kaydı: (kayıt numarası, motorlarda harcanan süreler); başka bir karta aitse `None`.
fn parse_client(text: &str, card: &str) -> Option<(u64, Vec<(u32, u64)>)> {
    let (mut client, mut ours) = (None, false);
    let mut engines: Vec<(u32, u64)> = Vec::new();
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else { continue };
        let value = value.trim();
        match key {
            "drm-pdev" => ours = value == card,
            "drm-client-id" => client = value.parse().ok(),
            _ => {
                let Some(engine) = key.strip_prefix("drm-engine-") else { continue };
                let Some(time) = value.strip_suffix("ns").and_then(|v| v.trim().parse::<u64>().ok()) else { continue };
                let engine = hash_str(engine) as u32;
                match engines.iter_mut().find(|e| e.0 == engine) {
                    Some(known) => known.1 += time,
                    None => engines.push((engine, time)),
                }
            }
        }
    }
    client.filter(|_| ours).map(|client| (client, engines))
}

impl Clients {
    fn new(root: &Path, card: String) -> Clients {
        Clients { proc: root.join("proc"), card, files: HashMap::new(), spent: HashMap::new(), last: None, round: 0 }
    }

    /// Sürecin açık tuttuğu ekran kartı dosyaları.
    fn graphics_files(&self, pid: u32) -> Vec<u32> {
        let folder = self.proc.join(format!("{pid}/fd"));
        let mut files = numbers(&folder);
        files.retain(|file| std::fs::read_link(folder.join(file.to_string())).is_ok_and(|target| target.starts_with("/dev/dri")));
        files
    }

    /// Süreç → (motor, yüzde).
    fn sample(&mut self, now: Instant) -> HashMap<u32, Vec<(u32, f32)>> {
        let last = self.last.replace(now);
        let elapsed = last.map_or(0.0, |last| now.duration_since(last).as_nanos() as f64);
        self.round = self.round.wrapping_add(1);
        let pids = numbers(&self.proc);
        self.files.retain(|pid, _| pids.binary_search(pid).is_ok());
        let mut out = HashMap::<u32, Vec<(u32, f32)>>::new();
        let mut spent = HashMap::with_capacity(self.spent.len());
        // Aynı kayıt birden çok dosyada, hatta süreçte açık olabilir: bir kez sayılır.
        let mut counted = HashSet::new();
        for pid in pids {
            // İlk ölçümde zaten çalışmakta olanlar yeni sayılmaz.
            let new = self.files.get(&pid).map_or(if last.is_some() { SCAN_NEW } else { 0 }, |known| known.1.saturating_sub(1));
            if new > 0 || pid % SCAN_EVERY == self.round % SCAN_EVERY || !self.files.contains_key(&pid) {
                let files = self.graphics_files(pid);
                self.files.insert(pid, (files, new));
            }
            for file in &self.files[&pid].0 {
                let Ok(text) = std::fs::read_to_string(self.proc.join(format!("{pid}/fdinfo/{file}"))) else { continue };
                let Some((client, engines)) = parse_client(&text, &self.card) else { continue };
                if !counted.insert(client) {
                    continue;
                }
                for (engine, time) in engines {
                    // Yeni görülen kaydın süresi geçmişe aittir. Çekirdek süreyi bir an geride verebilir.
                    let before = self.spent.get(&(client, engine)).copied();
                    let time = time.max(before.unwrap_or(0));
                    spent.insert((client, engine), time);
                    let worked = time - before.unwrap_or(time);
                    if worked > 0 && elapsed > 0.0 {
                        out.entry(pid).or_default().push((engine, (worked as f64 / elapsed * 100.0) as f32));
                    }
                }
            }
        }
        self.spent = spent;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// Sistemin `/sys` ve `/proc` klasörlerinin yerine geçen ağaç.
    struct Tree(PathBuf);

    impl Tree {
        fn new(name: &str) -> Tree {
            let root = std::env::temp_dir().join(format!("pc-aquarium-gpu-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).unwrap();
            let tree = Tree(root);
            tree.put("usr/share/libdrm/amdgpu.ids", "# List of AMDGPU IDs\n\n1.0.0\n15BF,\tC4,\tAMD Radeon 780M Graphics\n73BF,\tC1,\tAMD Radeon RX 6800 XT\n");
            tree
        }

        fn put(&self, path: &str, text: &str) {
            let path = self.0.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }

        fn device(&self, address: &str, files: &[(&str, &str)]) {
            for (file, text) in files {
                self.put(&format!("sys/bus/pci/devices/{address}/{file}"), &format!("{text}\n"));
            }
        }

        /// Süreç `pid`, `file` numarasıyla ekran kartını açık tutar.
        fn client(&self, pid: u32, file: u32, card: &str, client: u64, engines: &[(&str, u64)]) {
            let link = self.0.join(format!("proc/{pid}/fd/{file}"));
            std::fs::create_dir_all(link.parent().unwrap()).unwrap();
            let _ = std::os::unix::fs::symlink("/dev/dri/renderD128", link);
            let engines: String = engines.iter().map(|(name, ms)| format!("drm-engine-{name}:\t{} ns\n", ms * 1_000_000)).collect();
            self.put(&format!("proc/{pid}/fdinfo/{file}"), &format!("pos:\t0\nflags:\t02100002\nmnt_id:\t26\nino:\t652\ndrm-driver:\tamdgpu\ndrm-client-id:\t{client}\ndrm-pdev:\t{card}\npasid:\t32771\ndrm-memory-vram:\t2048 KiB\ndrm-engine-capacity-gfx:\t1\n{engines}"));
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const RADEON: [(&str, &str); 9] = [
        ("class", "0x030000"),
        ("vendor", "0x1002"),
        ("device", "0x73bf"),
        ("revision", "0xc1"),
        ("gpu_busy_percent", "37"),
        ("mem_info_vram_total", "17163091968"),
        ("mem_info_vram_used", "1610612736"),
        ("mem_info_gtt_total", "16777216000"),
        ("mem_info_gtt_used", "52428800"),
    ];
    const APU: [(&str, &str); 10] = [
        ("class", "0x030000"),
        ("vendor", "0x1002"),
        ("device", "0x15bf"),
        ("revision", "0xc4"),
        ("gpu_busy_percent", "12"),
        ("mem_info_vram_total", "536870912"),
        ("mem_info_vram_used", "268435456"),
        ("mem_info_gtt_total", "8589934592"),
        ("mem_info_gtt_used", "1073741824"),
        ("hwmon/hwmon4/in1_label", "vddnb"),
    ];

    #[test]
    fn a_radeon_is_read_from_the_drivers_files() {
        let tree = Tree::new("radeon");
        tree.device("0000:03:00.0", &RADEON);
        let stats = Monitor::find(&tree.0).unwrap().sample().unwrap().finish();
        assert_eq!((stats.name.as_str(), stats.shared, stats.load), ("AMD Radeon RX 6800 XT", false, Some(37.0)));
        // Ayrı kartta yalnızca kendi belleği sayılır.
        assert_eq!((stats.used_mb, stats.total_mb), (Some(1536.0), 16368.0));
    }

    #[test]
    fn integrated_graphics_count_system_memory_too() {
        let tree = Tree::new("apu");
        tree.device("0000:c4:00.0", &APU);
        let stats = Monitor::find(&tree.0).unwrap().sample().unwrap().finish();
        assert_eq!((stats.name.as_str(), stats.shared, stats.load), ("AMD Radeon 780M Graphics", true, Some(12.0)));
        assert_eq!((stats.used_mb, stats.total_mb), (Some(256.0 + 1024.0), 512.0 + 8192.0));
    }

    #[test]
    fn the_card_with_the_most_memory_is_followed() {
        let tree = Tree::new("choice");
        assert!(Monitor::find(&tree.0).is_none());
        // Ekran kartı olmayan AMD aygıtı ve Intel kartı.
        tree.device("0000:00:01.0", &[("class", "0x060000"), ("vendor", "0x1002"), ("mem_info_vram_total", "99999999999")]);
        tree.device("0000:00:02.0", &[("class", "0x030000"), ("vendor", "0x8086")]);
        assert!(Monitor::find(&tree.0).is_none());
        tree.device("0000:c4:00.0", &APU);
        assert_eq!(Monitor::find(&tree.0).unwrap().name, "AMD Radeon 780M Graphics");
        tree.device("0000:03:00.0", &RADEON);
        assert_eq!(Monitor::find(&tree.0).unwrap().name, "AMD Radeon RX 6800 XT");
        // Listede olmayan kart da izlenir.
        tree.device("0000:03:00.0", &[("revision", "0xff")]);
        assert_eq!(Monitor::find(&tree.0).unwrap().name, "AMD Radeon");
    }

    #[test]
    fn a_sleeping_card_is_left_alone() {
        let tree = Tree::new("asleep");
        tree.device("0000:03:00.0", &RADEON);
        tree.device("0000:03:00.0", &[("power/runtime_status", "active")]);
        let mut monitor = Monitor::find(&tree.0).unwrap();
        assert_eq!(monitor.sample().unwrap().stats.load, Some(37.0));
        tree.device("0000:03:00.0", &[("power/runtime_status", "suspended")]);
        let stats = monitor.sample().unwrap().finish();
        assert_eq!((stats.load, stats.used_mb, stats.total_mb), (Some(0.0), Some(0.0), 16368.0));
        // Uyuyan NVIDIA kartı için sürücünün kitaplığı hiç açılmaz.
        tree.device("0000:01:00.0", &[("class", "0x030200"), ("vendor", "0x10de"), ("power/runtime_status", "suspended")]);
        assert_eq!(Monitor::find(&tree.0).unwrap().name, "AMD Radeon RX 6800 XT");
    }

    #[test]
    fn a_card_that_answers_nothing_has_no_jellyfish() {
        let tree = Tree::new("silent");
        tree.device("0000:03:00.0", &RADEON);
        let mut monitor = Monitor::find(&tree.0).unwrap();
        tree.device("0000:03:00.0", &[("gpu_busy_percent", ""), ("mem_info_vram_used", "?")]);
        assert!(monitor.sample().is_none());
        // Yük okunamasa da bellek gösterilir.
        tree.device("0000:03:00.0", &[("mem_info_vram_used", "1048576")]);
        let stats = monitor.sample().unwrap().finish();
        assert_eq!((stats.load, stats.used_mb), (None, Some(1.0)));
    }

    #[test]
    fn programs_are_credited_with_their_time_on_the_card() {
        const CARD: &str = "0000:03:00.0";
        let engine = |name: &str| hash_str(name) as u32;
        let tree = Tree::new("clients");
        // 10: tarayıcı; 11: aynı kaydı paylaşan yardımcısı; 12: öteki kartı kullanan; 13: kartla işi olmayan.
        tree.client(10, 5, CARD, 71, &[("gfx", 1000), ("dec", 400)]);
        tree.client(10, 6, CARD, 71, &[("gfx", 1000), ("dec", 400)]);
        tree.client(11, 9, CARD, 71, &[("gfx", 1000), ("dec", 400)]);
        tree.client(12, 4, "0000:c4:00.0", 90, &[("gfx", 1000)]);
        tree.put("proc/13/fdinfo/0", "pos:\t0\n");
        let mut clients = Clients::new(&tree.0, CARD.to_string());
        let start = Instant::now();
        // İlk görülen kaydın süresi geçmişe aittir.
        assert!(clients.sample(start).is_empty());

        tree.client(10, 5, CARD, 71, &[("gfx", 1600), ("dec", 700)]);
        tree.client(12, 4, "0000:c4:00.0", 90, &[("gfx", 2000)]);
        let mut shares = clients.sample(start + Duration::from_secs(2));
        assert_eq!(shares.len(), 1);
        shares.get_mut(&10).unwrap().sort_by(|a, b| b.1.total_cmp(&a.1));
        assert_eq!(shares[&10], [(engine("gfx"), 30.0), (engine("dec"), 15.0)]);

        // Süre bir an geride verilirse eksiye düşmez, sonraki ölçüm de fazladan saymaz.
        tree.client(10, 5, CARD, 71, &[("gfx", 1500), ("dec", 700)]);
        assert!(clients.sample(start + Duration::from_secs(3)).is_empty());
        tree.client(10, 5, CARD, 71, &[("gfx", 1700), ("dec", 700)]);
        assert_eq!(clients.sample(start + Duration::from_secs(4))[&10], [(engine("gfx"), 10.0)]);
    }

    #[test]
    fn files_opened_later_are_noticed() {
        const CARD: &str = "0000:03:00.0";
        let gfx = hash_str("gfx") as u32;
        let tree = Tree::new("files");
        tree.put("proc/20/fdinfo/0", "pos:\t0\n");
        let mut clients = Clients::new(&tree.0, CARD.to_string());
        let start = Instant::now();
        let at = |second: u32| start + Duration::from_secs(second as u64);
        clients.sample(at(0));
        // Eskiden beri çalışan süreç kartı kullanmaya başlar: en geç sırası geldiğinde bulunur.
        tree.client(20, 7, CARD, 5, &[("gfx", 0)]);
        (1..=SCAN_EVERY).for_each(|second| drop(clients.sample(at(second))));
        // Yeni açılan süreç kartı biraz sonra açar: bir sonraki ölçümde bulunur.
        tree.put("proc/21/fdinfo/0", "pos:\t0\n");
        clients.sample(at(SCAN_EVERY + 1));
        tree.client(21, 3, CARD, 6, &[("gfx", 0)]);
        clients.sample(at(SCAN_EVERY + 2));
        tree.client(20, 7, CARD, 5, &[("gfx", 500)]);
        tree.client(21, 3, CARD, 6, &[("gfx", 250)]);
        let after = clients.sample(at(SCAN_EVERY + 3));
        assert_eq!((&after[&20][..], &after[&21][..]), (&[(gfx, 50.0)][..], &[(gfx, 25.0)][..]));
        // Kapanan süreçler unutulur.
        std::fs::remove_dir_all(tree.0.join("proc/20")).unwrap();
        std::fs::remove_dir_all(tree.0.join("proc/21")).unwrap();
        assert!(clients.sample(at(SCAN_EVERY + 4)).is_empty());
        assert!(clients.files.is_empty() && clients.spent.is_empty());
    }

    #[test]
    fn engine_names_do_not_share_a_number() {
        let names = ["gfx", "compute", "dma", "dec", "enc", "enc_1", "jpeg", "vpe"];
        let numbers: HashSet<u32> = names.iter().map(|n| hash_str(n) as u32).collect();
        assert_eq!(numbers.len(), names.len());
        // Aynı adla iki satır tek motordur; motorun sayısını veren satır süre değildir.
        let text = "drm-pdev:\t0000:03:00.0\ndrm-client-id:\t8\ndrm-engine-dec:\t5 ns\ndrm-engine-dec:\t7 ns\ndrm-engine-capacity-dec:\t2\n";
        assert_eq!(parse_client(text, "0000:03:00.0"), Some((8, vec![(hash_str("dec") as u32, 12)])));
        assert_eq!(parse_client(text, "0000:04:00.0"), None);
        assert_eq!(parse_client("pos:\t0\nflags:\t02\n", "0000:03:00.0"), None);
    }
}
