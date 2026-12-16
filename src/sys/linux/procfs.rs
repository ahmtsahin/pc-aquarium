//! Süreçler ve TCP bağlantıları, `/proc` dosya sisteminden.
//!
//! Bellek ölçüsü, bir sürecin bellekte duran ve yalnızca kendisine ait olan sayfalarıdır
//! (`statm` dosyasında "resident − shared"). GNOME Sistem İzleyicisi'nin "Bellek" sütunu da budur
//! ve Windows'taki özel çalışma kümesinin karşılığıdır: süreçlerin ortak kullandığı kitaplıklar
//! her süreçte yeniden sayılmaz, çok süreçli bir program olduğundan büyük görünmez.

use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::OnceLock;
use std::time::Instant;

/// Çekirdeğin sakladığı süreç adı en çok bu kadar bayttır; uzun adlar kesilir.
const COMM_MAX: usize = 15;
/// `stat` dosyasındaki bayraklarda "çekirdeğin kendi iş parçacığı" biti (PF_KTHREAD).
const KERNEL_THREAD: u64 = 0x0020_0000;

/// Bir bellek sayfasının boyutu (bayt).
pub fn page_size() -> u64 {
    static SIZE: OnceLock<u64> = OnceLock::new();
    *SIZE.get_or_init(|| match unsafe { libc::sysconf(libc::_SC_PAGESIZE) } {
        n if n > 0 => n as u64,
        _ => 4096,
    })
}

/// İşlemci sürelerinin sayıldığı birim: saniyedeki adım sayısı.
fn ticks_per_second() -> f64 {
    static HZ: OnceLock<f64> = OnceLock::new();
    *HZ.get_or_init(|| match unsafe { libc::sysconf(libc::_SC_CLK_TCK) } {
        n if n > 0 => n as f64,
        _ => 100.0,
    })
}

/// Çalışan süreçlerin numaraları.
fn pids() -> impl Iterator<Item = u32> {
    std::fs::read_dir("/proc").into_iter().flatten().flatten().filter_map(|e| e.file_name().to_str().and_then(|s| s.parse::<u32>().ok()))
}

/// `statm` dosyasından (bellekte duran sayfa, başka süreçlerle paylaşılan sayfa).
pub fn statm(path: &str) -> Option<(u64, u64)> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut fields = text.split_ascii_whitespace().skip(1);
    Some((fields.next()?.parse().ok()?, fields.next()?.parse().ok()?))
}

#[derive(Debug, PartialEq)]
struct Stat<'a> {
    /// Çekirdeğin sakladığı ad (en çok 15 bayt).
    comm: &'a str,
    state: u8,
    kernel: bool,
    /// Kullanıcı ve çekirdek kipinde harcanan işlemci süresi (adım).
    ticks: u64,
    /// Sürecin başladığı an: aynı numarayı sonradan alan başka bir süreçten ayırır.
    start: u64,
}

fn parse_stat(text: &str) -> Option<Stat<'_>> {
    // Ad ayraç içindedir ve içinde boşluk ya da ayraç olabilir: son kapanan ayraca kadar okunur.
    let open = text.find('(')?;
    let close = text.rfind(')')?;
    if close < open {
        return None;
    }
    // Addan sonra: durum, üst süreç, grup, oturum, uçbirim, uçbirim grubu, bayraklar, dört sayfa
    // hatası sayacı, kullanıcı ve çekirdek süreleri, ..., yirminci sırada başlangıç anı.
    let fields: Vec<&str> = text[close + 1..].split_ascii_whitespace().collect();
    let number = |i: usize| fields.get(i).and_then(|f| f.parse::<u64>().ok());
    Some(Stat { comm: &text[open + 1..close], state: *fields.first()?.as_bytes().first()?, kernel: number(6)? & KERNEL_THREAD != 0, ticks: number(11)? + number(12)?, start: number(19)? })
}

/// Yolun son parçası.
fn base(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Çekirdeğin kestiği adın tamamı: komut satırının ilk iki sözcüğünden biri bu adla başlıyorsa o.
fn full_name(comm: &str, argv: &[String]) -> String {
    if comm.len() >= COMM_MAX {
        for arg in argv.iter().take(2) {
            // Süreç başlığını yeniden yazmışsa ("nginx: worker process") ilk sözcük alınır.
            let word = if arg.starts_with('/') { base(arg) } else { base(arg.split([' ', ':']).next().unwrap_or("")) };
            if word.len() > comm.len() && word.as_bytes().starts_with(comm.as_bytes()) {
                return word.to_string();
            }
        }
    }
    comm.to_string()
}

/// Sürüm eki atılmış yorumlayıcı adı ("python3.12" → "python"); yorumlayıcı değilse `None`.
fn interpreter(exe: &str) -> Option<&'static str> {
    const KNOWN: [&str; 14] = ["python", "perl", "ruby", "php", "lua", "node", "nodejs", "bash", "sh", "dash", "zsh", "ksh", "gjs", "gjs-console"];
    let stem = exe.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    KNOWN.into_iter().find(|k| k.eq_ignore_ascii_case(stem))
}

/// Sürecin ait olduğu programın adı.
///
/// Çalıştırılan dosyanın adı kullanılır: bir programın bütün süreçleri (tarayıcının sekmeleri,
/// yardımcıları) böylece tek adda toplanır. Dosya okunamıyorsa (başka kullanıcının süreci)
/// çekirdeğin sakladığı ad alınır.
pub fn program_name(exe: Option<&str>, comm: &str, argv: &[String]) -> String {
    let Some(exe) = exe.map(|e| e.strip_suffix(" (deleted)").unwrap_or(e)).filter(|e| !e.is_empty()) else {
        return full_name(comm, argv);
    };
    if exe.starts_with("wine") {
        // Wine ile çalışan Windows programı: adı komut satırındaki .exe dosyasıdır.
        let windows = argv.first().map(|a| a.rsplit(['\\', '/']).next().unwrap_or(a)).filter(|a| a.len() > 4 && a.to_ascii_lowercase().ends_with(".exe"));
        return windows.unwrap_or(exe).to_string();
    }
    if let Some(name) = interpreter(exe) {
        // Betik doğrudan çalıştırıldıysa çekirdek süreç adını betiğin adından alır: program odur.
        if let Some(script) = argv.get(1).map(|a| base(a)).filter(|s| !s.is_empty() && !s.starts_with('-')) {
            let cut = &script.as_bytes()[..script.len().min(COMM_MAX)];
            if cut == comm.as_bytes() && !comm.eq_ignore_ascii_case(name) {
                return script.to_string();
            }
        }
        return name.to_string();
    }
    exe.to_string()
}

/// Süreç bir systemd hizmet biriminde mi çalışıyor? (`/proc/<pid>/cgroup` içeriğinden.)
///
/// Arka plan hizmetleri (ağ yöneticisi, ses sunucusu, masaüstünün yardımcıları) birer hizmet
/// biriminde, kullanıcının açtığı programlar ise birer "scope" biriminde çalışır.
pub fn in_service(cgroup: &str) -> bool {
    // Tek sıradüzenli düzende satır "0::/yol", eski düzende "1:name=systemd:/yol" biçimindedir.
    let Some(path) = cgroup.lines().find_map(|l| l.strip_prefix("0::").or_else(|| l.split_once(":name=systemd:").map(|p| p.1))) else { return false };
    // En içteki birime bakılır: oturumdaki her süreç zaten "user@1000.service"in altındadır.
    let Some(unit) = path.trim_end().rsplit('/').find(|p| p.ends_with(".service") || p.ends_with(".scope")) else { return false };
    // Masaüstünün başlattığı uygulamalar da birer birimdir ("app-…"; D-Bus ile açılanlar "dbus-:…").
    unit.ends_with(".service") && !unit.starts_with("app-") && !unit.starts_with("dbus-:")
}

/// Bir sürecin o anki ölçümü.
pub struct Proc {
    pub pid: u32,
    pub name: String,
    /// Arka plan hizmeti mi (bkz. `in_service`)?
    pub service: bool,
    /// Yalnızca bu sürece ait, bellekte duran sayfalar (bayt).
    pub mem: u64,
    /// İşlemcinin toplam gücüne oranla yüzde (0..100).
    pub cpu: f32,
}

struct Known {
    start: u64,
    comm: String,
    ticks: u64,
    name: String,
    service: bool,
}

/// Süreçleri örnekler; işlemci kullanımı iki örnek arasındaki farktan hesaplanır.
#[derive(Default)]
pub struct Reader {
    known: HashMap<u32, Known>,
    last: Option<Instant>,
}

/// Plasma'daki duvar kâğıdı türümüzün, akvaryumun kapandığını öğrenmek için beklettiği yardımcı
/// süreç mü (bkz. `plasma`)? O da akvaryumun bir parçasıdır, ayrı bir balık olmaz.
fn waits_for_us(comm: &str, argv: &[String]) -> bool {
    comm == "flock" && argv.iter().any(|a| a.ends_with(super::plasma::LOCK_FILE))
}

/// Yeni görülen bir sürecin adı ve hizmet olup olmadığı.
fn identify(pid: u32, comm: &str) -> (String, bool) {
    let exe = std::fs::read_link(format!("/proc/{pid}/exe")).ok().and_then(|p| p.file_name().map(|f| f.to_string_lossy().into_owned()));
    let argv: Vec<String> = std::fs::read(format!("/proc/{pid}/cmdline")).map(|b| b.split(|c| *c == 0).filter(|a| !a.is_empty()).take(3).map(|a| String::from_utf8_lossy(a).into_owned()).collect()).unwrap_or_default();
    if waits_for_us(comm, &argv) {
        return (env!("CARGO_PKG_NAME").to_string(), false);
    }
    let service = std::fs::read_to_string(format!("/proc/{pid}/cgroup")).map(|t| in_service(&t)).unwrap_or(false);
    (program_name(exe.as_deref(), comm, &argv), service)
}

impl Reader {
    pub fn sample(&mut self, cores: f32) -> Vec<Proc> {
        let now = Instant::now();
        let elapsed = self.last.map(|t| now.duration_since(t).as_secs_f64()).unwrap_or(0.0);
        self.last = Some(now);
        let (page, hz) = (page_size(), ticks_per_second());
        let mut out = Vec::with_capacity(self.known.len() + 16);
        let mut alive = HashSet::with_capacity(self.known.len() + 16);
        for pid in pids() {
            let Ok(text) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else { continue };
            let Some(stat) = parse_stat(&text) else { continue };
            // Çekirdeğin kendi iş parçacıkları ve kapanmış ama henüz toplanmamış süreçler program değildir.
            if stat.kernel || matches!(stat.state, b'Z' | b'X') {
                continue;
            }
            let Some((resident, shared)) = statm(&format!("/proc/{pid}/statm")) else { continue };
            alive.insert(pid);
            let (name, service, cpu) = match self.known.get_mut(&pid) {
                // Ad ve tür, süreç aynı kaldıkça (başka bir programı çalıştırmaya geçmedikçe) saklanır.
                Some(k) if k.start == stat.start && k.comm == stat.comm => {
                    let used = stat.ticks.saturating_sub(k.ticks) as f64 / hz;
                    k.ticks = stat.ticks;
                    let cpu = if elapsed > 0.0 { (used / elapsed * 100.0) as f32 / cores.max(1.0) } else { 0.0 };
                    (k.name.clone(), k.service, cpu.clamp(0.0, 100.0))
                }
                _ => {
                    let (name, service) = identify(pid, stat.comm);
                    self.known.insert(pid, Known { start: stat.start, comm: stat.comm.to_string(), ticks: stat.ticks, name: name.clone(), service });
                    (name, service, 0.0)
                }
            };
            out.push(Proc { pid, name, service, mem: resident.saturating_sub(shared) * page, cpu });
        }
        self.known.retain(|pid, _| alive.contains(pid));
        out
    }
}

// ---------------------------------------------------------------------------
// TCP bağlantıları
// ---------------------------------------------------------------------------

/// Kurulmuş bir TCP bağlantısı.
#[derive(Debug, PartialEq)]
pub struct Socket {
    /// Yuvanın numarası: hangi sürecin açık dosyası olduğu bununla bulunur.
    pub inode: u64,
    pub uid: u32,
    pub local_port: u16,
    pub remote: IpAddr,
    pub remote_port: u16,
}

/// Adres, çekirdeğin yazdığı biçimde: dörder baytlık sözcükler, her biri makinenin bayt sırasıyla
/// onaltılık yazılmış.
fn parse_address(hex: &str, v6: bool) -> Option<IpAddr> {
    let words = if v6 { 4 } else { 1 };
    if hex.len() != words * 8 || !hex.is_ascii() {
        return None;
    }
    let mut bytes = [0u8; 16];
    for i in 0..words {
        let word = u32::from_str_radix(&hex[i * 8..i * 8 + 8], 16).ok()?;
        bytes[i * 4..i * 4 + 4].copy_from_slice(&word.to_ne_bytes());
    }
    Some(if v6 { IpAddr::V6(Ipv6Addr::from(bytes)) } else { IpAddr::V4(Ipv4Addr::new(bytes[0], bytes[1], bytes[2], bytes[3])) })
}

/// `/proc/net/tcp` ya da `tcp6` içeriğindeki kurulmuş bağlantılar.
///
/// Satır: sıra, yerel adres:kapı, uzak adres:kapı, durum, iki kuyruk, zamanlayıcı, yeniden
/// gönderim, kullanıcı, zaman aşımı, yuva numarası, ...
pub fn parse_tcp(text: &str, v6: bool, out: &mut Vec<Socket>) {
    for line in text.lines().skip(1) {
        let f: Vec<&str> = line.split_ascii_whitespace().collect();
        // 01: bağlantı kurulmuş.
        if f.len() < 10 || f[3] != "01" {
            continue;
        }
        let (Some((_, local_port)), Some((address, remote_port))) = (f[1].rsplit_once(':'), f[2].rsplit_once(':')) else { continue };
        let (Ok(local_port), Ok(remote_port), Ok(uid), Ok(inode)) = (u16::from_str_radix(local_port, 16), u16::from_str_radix(remote_port, 16), f[7].parse::<u32>(), f[9].parse::<u64>()) else { continue };
        let Some(remote) = parse_address(address, v6) else { continue };
        out.push(Socket { inode, uid, local_port, remote, remote_port });
    }
}

/// Bağlantıların hangi sürece ait olduğunu bulur.
///
/// Çekirdeğin bağlantı tablosunda süreç numarası yoktur, yalnızca yuvanın numarası vardır;
/// sahibi, süreçlerin açık dosyaları (`/proc/<pid>/fd`) taranarak bulunur. Tarama pahalı olduğu
/// için bulunan sahipler saklanır ve yalnızca yeni bir bağlantı görüldüğünde yeniden taranır.
#[derive(Default)]
pub struct Sockets {
    owner: HashMap<u64, u32>,
    /// Sahibi bulunamayan yuvalar: her ölçümde yeniden aranmaz.
    orphan: HashSet<u64>,
    samples: u32,
}

impl Sockets {
    /// Kurulmuş bağlantılar, sahipleriyle: (süreç, bağlantı).
    pub fn connections(&mut self) -> Vec<(u32, Socket)> {
        let mut table = Vec::new();
        for (path, v6) in [("/proc/net/tcp", false), ("/proc/net/tcp6", true)] {
            if let Ok(text) = std::fs::read_to_string(path) {
                parse_tcp(&text, v6, &mut table);
            }
        }
        // Başka kullanıcıların süreçlerinin açık dosyaları (yönetici değilsek) okunamaz: onların
        // bağlantılarının sahibi öğrenilemez. Numarası sıfır olan yuva henüz bir sürece verilmemiştir.
        let me = unsafe { libc::geteuid() };
        table.retain(|s| s.inode != 0 && (me == 0 || s.uid == me));

        let live: HashSet<u64> = table.iter().map(|s| s.inode).collect();
        // Kapanan bağlantılar ve kapanan süreçlerin bağlantıları (yuva bir alt süreçte yaşıyor olabilir) unutulur.
        let mut gone: HashMap<u32, bool> = HashMap::new();
        self.owner.retain(|inode, pid| live.contains(inode) && !*gone.entry(*pid).or_insert_with(|| !std::path::Path::new(&format!("/proc/{pid}")).exists()));
        self.samples += 1;
        if self.samples % 20 == 0 {
            // Arada bir, bulunamayanlar yeniden aranır.
            self.orphan.clear();
        }
        self.orphan.retain(|inode| live.contains(inode));

        let mut missing: HashSet<u64> = live.iter().copied().filter(|i| !self.owner.contains_key(i) && !self.orphan.contains(i)).collect();
        if !missing.is_empty() {
            // Önce zaten bağlantısı olan süreçlere bakılır: yeni bağlantıyı çoğunlukla onlar açar.
            let mut first: Vec<u32> = self.owner.values().copied().collect();
            first.sort_unstable();
            first.dedup();
            let rest: Vec<u32> = pids().filter(|p| first.binary_search(p).is_err()).collect();
            for pid in first.into_iter().chain(rest) {
                if missing.is_empty() {
                    break;
                }
                self.scan(pid, &mut missing);
            }
            self.orphan.extend(missing);
        }
        table.into_iter().filter_map(|s| self.owner.get(&s.inode).map(|pid| (*pid, s))).collect()
    }

    /// Sürecin açık dosyaları arasında aranan yuvalar varsa sahibi olarak yazar.
    fn scan(&mut self, pid: u32, missing: &mut HashSet<u64>) {
        let Ok(dir) = std::fs::read_dir(format!("/proc/{pid}/fd")) else { return };
        for entry in dir.flatten() {
            let Ok(target) = std::fs::read_link(entry.path()) else { continue };
            let Some(inode) = target.to_str().and_then(|t| t.strip_prefix("socket:[")).and_then(|t| t.strip_suffix(']')).and_then(|t| t.parse::<u64>().ok()) else { continue };
            if missing.remove(&inode) {
                self.owner.insert(inode, pid);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn stat_lines_survive_spaces_and_brackets_in_the_name() {
        let line = "4242 (Web Content) S 4100 4100 4100 0 -1 4194560 9000 0 12 0 345 67 0 0 20 0 28 0 987654 3000000000 51234 18446744073709551615 1 1 0 0 0 0 0 4096 17663 0 0 0 17 3 0 0 0 0 0";
        let stat = parse_stat(line).unwrap();
        assert_eq!((stat.comm, stat.state, stat.kernel, stat.ticks, stat.start), ("Web Content", b'S', false, 345 + 67, 987654));
        // Addaki ayraçlar alanları kaydırmaz.
        let odd = "77 (a) b) c) R 1 77 77 0 -1 4194304 1 0 0 0 5 6 0 0 20 0 1 0 4321 0 0";
        let stat = parse_stat(odd).unwrap();
        assert_eq!((stat.comm, stat.state, stat.ticks, stat.start), ("a) b) c", b'R', 11, 4321));
        // Çekirdeğin iş parçacığı.
        let kernel = "17 (kworker/0:1-events) I 2 0 0 0 -1 69238880 0 0 0 0 0 9 0 0 20 0 1 0 31 0 0";
        assert!(parse_stat(kernel).unwrap().kernel);
        assert!(parse_stat("çöp").is_none());
        assert!(parse_stat("1 (kısa) S 0").is_none());
    }

    #[test]
    fn a_program_is_named_after_the_file_it_runs() {
        // Bir programın yardımcı süreçleri aynı dosyayı çalıştırır: çekirdeğin sakladığı ad ne olursa olsun tek programdır.
        assert_eq!(program_name(Some("firefox"), "Isolated Web Co", &args(&["/usr/lib/firefox/firefox", "-contentproc"])), "firefox");
        assert_eq!(program_name(Some("chrome (deleted)"), "chrome", &args(&["/opt/google/chrome/chrome"])), "chrome");
        // Yorumlayıcılar sürüm eki olmadan anılır; doğrudan çalıştırılan betik kendi adını alır.
        assert_eq!(program_name(Some("python3.12"), "python3", &args(&["python3", "sunucu.py"])), "python");
        assert_eq!(program_name(Some("python3.12"), "networkd-dispat", &args(&["/usr/bin/python3", "/usr/bin/networkd-dispatcher", "--run-startup-triggers"])), "networkd-dispatcher");
        assert_eq!(program_name(Some("node"), "MainThread", &args(&["node", "/srv/app/index.js"])), "node");
        assert_eq!(program_name(Some("bash"), "bash", &args(&["-bash"])), "bash");
        // Wine: Windows programının adı.
        assert_eq!(program_name(Some("wine64-preloader"), "Game.exe", &args(&["Z:\\oyunlar\\Bir Oyun\\Game.exe", "-windowed"])), "Game.exe");
        assert_eq!(program_name(Some("wineserver"), "wineserver", &args(&["/usr/bin/wineserver"])), "wineserver");
    }

    #[test]
    fn other_users_processes_fall_back_to_the_kernel_name() {
        // Kesilmiş ad komut satırından tamamlanır.
        assert_eq!(program_name(None, "systemd-journal", &args(&["/usr/lib/systemd/systemd-journald"])), "systemd-journald");
        assert_eq!(program_name(None, "NetworkManager", &args(&["/usr/sbin/NetworkManager", "--no-daemon"])), "NetworkManager");
        // Kısa ad olduğu gibi kalır: açılış süreci "/sbin/init" diye çalıştırılsa da adı systemd'dir.
        assert_eq!(program_name(None, "systemd", &args(&["/sbin/init", "splash"])), "systemd");
        assert_eq!(program_name(None, "sshd", &args(&["sshd: ayse [priv]"])), "sshd");
        // Komut satırı yoksa ya da uymuyorsa çekirdeğin adı.
        assert_eq!(program_name(None, "unattended-upgr", &[]), "unattended-upgr");
        assert_eq!(program_name(Some(""), "kthreadd", &[]), "kthreadd");
    }

    #[test]
    fn the_helper_of_our_wallpaper_type_is_no_fish_of_its_own() {
        assert!(waits_for_us("flock", &args(&["flock", "-s", "/run/user/1000/pc-aquarium-wallpaper.lock"])));
        assert!(!waits_for_us("flock", &args(&["flock", "-s", "/tmp/other.lock"])));
        assert!(!waits_for_us("less", &args(&["less", "/run/user/1000/pc-aquarium-wallpaper.lock"])));
    }

    #[test]
    fn background_services_are_told_apart_from_apps() {
        assert!(in_service("0::/system.slice/NetworkManager.service\n"));
        assert!(in_service("0::/user.slice/user-1000.slice/user@1000.service/session.slice/org.gnome.SettingsDaemon.Color.service\n"));
        // Hizmetin kendi alt grubundaki süreç de hizmettir.
        assert!(in_service("0::/system.slice/docker.service/kubepods\n"));
        // Eski (çok sıradüzenli) düzen.
        assert!(in_service("12:pids:/system.slice/cron.service\n1:name=systemd:/system.slice/cron.service\n"));
        // Kullanıcının açtığı programlar: uygulama birimleri ve oturumun kendisi.
        assert!(!in_service("0::/user.slice/user-1000.slice/user@1000.service/app.slice/app-gnome-firefox-4242.scope\n"));
        assert!(!in_service("0::/user.slice/user-1000.slice/user@1000.service/app.slice/app-org.kde.konsole@a1b2.service\n"));
        assert!(!in_service("0::/user.slice/user-1000.slice/user@1000.service/app.slice/dbus-:1.2-org.gnome.Calculator@0.service\n"));
        assert!(!in_service("0::/user.slice/user-1000.slice/session-2.scope\n"));
        assert!(!in_service("0::/user.slice/user-1000.slice/user@1000.service/init.scope\n"));
        assert!(!in_service("0::/init.scope\n"));
        // systemd olmayan dağıtımlar ve kapsayıcılar.
        assert!(!in_service("0::/\n"));
        assert!(!in_service(""));
    }

    #[test]
    fn the_connection_table_is_read_as_the_kernel_writes_it() {
        let v4 = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n   0: 0100007F:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 11111 1 0000000000000000 100 0 0 10 0\n   1: 0A00A8C0:D2F0 08080808:01BB 01 00000000:00000000 02:000004B4 00000000  1000        0 22222 2 0000000000000000 20 4 30 10 -1\n   2: 0A00A8C0:D2F2 22D8B85D:0050 06 00000000:00000000 00:00000000 00000000  1000        0 0 1 0000000000000000 20 4 30 10 -1\n";
        let mut table = Vec::new();
        parse_tcp(v4, false, &mut table);
        // Dinleyen ve kapanmakta olan yuvalar sayılmaz.
        assert_eq!(table, vec![Socket { inode: 22222, uid: 1000, local_port: 0xD2F0, remote: IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8)), remote_port: 443 }]);

        let v6 = "  sl  local_address                         remote_address                        st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n   0: 00000000000000000000000000000000:0016 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 3333 1 0000000000000000 100 0 0 10 0\n   1: B80D0120000000000000000001000000:C3A0 5014002A1B080140000000000E200000:01BB 01 00000000:00000000 00:00000000 00000000  1000        0 44444 1 0000000000000000 20 4 30 10 -1\n";
        let mut table = Vec::new();
        parse_tcp(v6, true, &mut table);
        assert_eq!(table.len(), 1);
        if cfg!(target_endian = "little") {
            assert_eq!(table[0].remote, IpAddr::V6("2a00:1450:4001:81b::200e".parse().unwrap()));
        }
        assert_eq!((table[0].inode, table[0].remote_port), (44444, 443));
        // Bozuk satırlar atlanır.
        let mut table = Vec::new();
        parse_tcp("başlık\n   0: çöp\n   1: 0A00A8C0:D2F0 0808:01BB 01 0 0 0 1000 0 5\n", false, &mut table);
        assert!(table.is_empty());
    }

    #[test]
    fn this_process_is_sampled_with_its_own_name() {
        let mut reader = Reader::default();
        let first = reader.sample(4.0);
        let me = first.iter().find(|p| p.pid == std::process::id()).expect("bu süreç listede yok");
        assert!(me.mem > 0);
        assert!(!me.name.is_empty());
        // İkinci örnekte işlemci kullanımı hesaplanır ve sınırların içindedir.
        std::thread::sleep(std::time::Duration::from_millis(60));
        let second = reader.sample(4.0);
        let me = second.iter().find(|p| p.pid == std::process::id()).unwrap();
        assert!((0.0..=100.0).contains(&me.cpu));
        // Numaralar tekrarsızdır.
        let mut pids: Vec<u32> = second.iter().map(|p| p.pid).collect();
        pids.sort_unstable();
        let count = pids.len();
        pids.dedup();
        assert_eq!(pids.len(), count);
    }
}
