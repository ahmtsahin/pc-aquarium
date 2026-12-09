//! Gösterim verisi: gerçek süreçler yerine inandırıcı bir örnek bilgisayar.
//!
//! Ekran görüntüsü ya da video paylaşırken kendi program listeni göstermek istemediğinde
//! `--demo` ile kullanılır. Değerler zamanla dalgalanır; programlar açılıp kapanır.

use super::procs::{categorize, friendly, stem};
use super::{cc, Category, ProcEntry, Snapshot};
use crate::util::Rng;

struct Item {
    name: &'static str,
    service: &'static str,
    mem: f32,
    cpu_base: f32,
    cpu: f32,
    procs: u32,
    countries: Vec<(u16, u32)>,
    school: bool,
    alive: bool,
    /// Ara sıra açılıp kapanan program.
    transient: bool,
    spike: f32,
    pid: u32,
}

pub struct Demo {
    rng: Rng,
    items: Vec<Item>,
    time: f32,
    seq: u64,
}

/// (ad, bellek MB, işlemci %, süreç sayısı, bağlantılar)
const SOLO: &[(&str, f32, f32, u32, &[(&str, u32)])] = &[
    ("chrome.exe", 2840.0, 4.5, 31, &[("US", 9), ("DE", 4), ("NL", 3), ("IE", 2), ("SG", 1), ("TR", 2)]),
    ("msedge.exe", 920.0, 1.2, 14, &[("US", 4), ("IE", 2), ("NL", 1)]),
    ("firefox.exe", 1350.0, 2.0, 9, &[("US", 3), ("DE", 2), ("FR", 1)]),
    ("MsMpEng.exe", 310.0, 1.6, 1, &[("US", 1), ("IE", 1)]),
    ("Code.exe", 1480.0, 3.0, 17, &[("US", 3), ("NL", 1)]),
    ("rust-analyzer.exe", 890.0, 5.0, 1, &[]),
    ("node.exe", 420.0, 1.4, 5, &[("US", 1), ("LN", 2)]),
    ("python.exe", 260.0, 0.8, 2, &[("LN", 1)]),
    ("WindowsTerminal.exe", 110.0, 0.3, 1, &[]),
    ("Discord.exe", 610.0, 1.1, 6, &[("US", 3), ("NL", 2), ("GB", 1)]),
    ("Telegram.exe", 280.0, 0.3, 1, &[("NL", 2), ("SG", 1)]),
    ("Slack.exe", 540.0, 0.6, 5, &[("US", 3), ("JP", 1)]),
    ("WhatsApp.exe", 330.0, 0.2, 2, &[("US", 1), ("IE", 1)]),
    ("Spotify.exe", 390.0, 0.9, 5, &[("SE", 3), ("US", 1), ("DE", 1)]),
    ("steamwebhelper.exe", 480.0, 0.8, 7, &[("US", 2), ("SE", 1), ("AT", 1)]),
    ("obs64.exe", 520.0, 7.5, 1, &[("US", 1)]),
    ("EXCEL.EXE", 310.0, 0.3, 1, &[("US", 1), ("IE", 1)]),
    ("WINWORD.EXE", 280.0, 0.2, 1, &[("US", 1)]),
    ("OUTLOOK.EXE", 450.0, 0.4, 1, &[("IE", 2), ("US", 1), ("NL", 1)]),
    ("OneDrive.exe", 150.0, 0.2, 1, &[("US", 2), ("IE", 1)]),
    ("explorer.exe", 240.0, 0.6, 1, &[]),
    ("System", 14.0, 0.9, 1, &[("LN", 1)]),
    ("Registry", 95.0, 0.0, 1, &[]),
    ("Memory Compression", 410.0, 0.1, 1, &[]),
    ("lsass.exe", 26.0, 0.1, 1, &[]),
    ("dwm.exe", 180.0, 1.8, 1, &[]),
    ("blender.exe", 1650.0, 11.0, 1, &[("NL", 1)]),
    ("Photoshop.exe", 2100.0, 1.0, 1, &[("US", 2), ("IE", 1)]),
    ("nvcontainer.exe", 60.0, 0.1, 3, &[("US", 1)]),
    ("SearchHost.exe", 210.0, 0.1, 1, &[("US", 1)]),
    ("qbittorrent.exe", 190.0, 1.5, 1, &[("TR", 3), ("DE", 2), ("FR", 2), ("RU", 2), ("BR", 1), ("JP", 1), ("CA", 1), ("IN", 1), ("KR", 1), ("AU", 1), ("PL", 1), ("ES", 1), ("IT", 1), ("UA", 1)]),
    ("zoom.exe", 360.0, 2.4, 2, &[("US", 2), ("DE", 1)]),
    ("thunderbird.exe", 340.0, 0.3, 1, &[("DE", 2), ("US", 1)]),
    ("java.exe", 780.0, 1.8, 1, &[("LN", 1)]),
    ("postgres.exe", 120.0, 0.3, 6, &[("LN", 2)]),
    ("Docker Desktop.exe", 460.0, 0.7, 4, &[("US", 1)]),
    ("vmmem", 1900.0, 2.2, 1, &[]),
    ("pc-aquarium.exe", 170.0, 2.5, 1, &[]),
];

/// Açılıp kapanan programlar.
const TRANSIENT: &[(&str, f32, f32, u32, &[(&str, u32)])] = &[
    ("notepad.exe", 28.0, 0.1, 1, &[]),
    ("vlc.exe", 130.0, 2.2, 1, &[]),
    ("cargo.exe", 140.0, 28.0, 1, &[("US", 2)]),
    ("CalculatorApp.exe", 46.0, 0.1, 1, &[]),
    ("SnippingTool.exe", 85.0, 0.4, 1, &[]),
    ("mspaint.exe", 62.0, 0.2, 1, &[]),
    ("Taskmgr.exe", 70.0, 1.2, 1, &[]),
    ("git.exe", 22.0, 4.0, 1, &[("US", 1)]),
];

/// Küçük yardımcı süreçler: sürüye katılırlar.
const HELPERS: &[(&str, f32)] = &[
    ("RuntimeBroker.exe", 34.0),
    ("ctfmon.exe", 22.0),
    ("sihost.exe", 35.0),
    ("taskhostw.exe", 18.0),
    ("StartMenuExperienceHost.exe", 80.0),
    ("TextInputHost.exe", 60.0),
    ("dllhost.exe", 14.0),
    ("ShellExperienceHost.exe", 70.0),
    ("audiodg.exe", 22.0),
    ("fontdrvhost.exe", 7.0),
    ("spoolsv.exe", 12.0),
    ("csrss.exe", 9.0),
    ("services.exe", 11.0),
    ("winlogon.exe", 8.0),
    ("conhost.exe", 9.0),
    ("WmiPrvSE.exe", 24.0),
    ("SecurityHealthSystray.exe", 12.0),
    ("smartscreen.exe", 28.0),
];

const SERVICES: &[(&str, &[(&str, u32)])] = &[
    ("Schedule", &[]),
    ("Dnscache", &[("LN", 1), ("US", 1)]),
    ("BITS", &[("US", 1)]),
    ("wuauserv", &[("US", 2), ("IE", 1)]),
    ("EventLog", &[]),
    ("Themes", &[]),
    ("AudioEndpointBuilder", &[]),
    ("Audiosrv", &[]),
    ("DcomLaunch", &[]),
    ("RpcSs", &[]),
    ("LSM", &[]),
    ("Winmgmt", &[]),
    ("WinHttpAutoProxySvc", &[]),
    ("nsi", &[]),
    ("Dhcp", &[("LN", 1)]),
    ("NlaSvc", &[("US", 1)]),
    ("netprofm", &[]),
    ("CryptSvc", &[("US", 1)]),
    ("ProfSvc", &[]),
    ("UserManager", &[]),
    ("Power", &[]),
    ("ShellHWDetection", &[]),
    ("SENS", &[]),
    ("SysMain", &[]),
    ("Wcmsvc", &[]),
    ("WlanSvc", &[]),
    ("TimeBrokerSvc", &[]),
    ("StateRepository", &[]),
    ("TokenBroker", &[("US", 1)]),
    ("CDPSvc", &[("US", 1), ("IE", 1)]),
    ("WpnService", &[("US", 1), ("SG", 1)]),
    ("LicenseManager", &[]),
    ("DoSvc", &[("TR", 2), ("DE", 1)]),
    ("iphlpsvc", &[]),
    ("LanmanServer", &[]),
    ("LanmanWorkstation", &[("LN", 1)]),
    ("FontCache", &[]),
    ("BFE", &[]),
    ("mpssvc", &[]),
    ("StorSvc", &[]),
    ("TabletInputService", &[]),
    ("DusmSvc", &[]),
    ("W32Time", &[("NL", 1)]),
    ("Spooler", &[]),
];

fn codes(list: &[(&str, u32)]) -> Vec<(u16, u32)> {
    list.iter().map(|(c, n)| (cc(c), *n)).collect()
}

impl Demo {
    pub fn new(seed: u64) -> Demo {
        let mut rng = Rng::new(seed);
        let mut items = Vec::new();
        let mut pid = 1000;
        let mut add = |items: &mut Vec<Item>, name: &'static str, service: &'static str, mem: f32, cpu: f32, procs: u32, countries: Vec<(u16, u32)>, school: bool, transient: bool, alive: bool| {
            pid += 4 * (1 + rng.below(40) as u32);
            items.push(Item { name, service, mem, cpu_base: cpu, cpu, procs, countries, school, alive, transient, spike: 0.0, pid });
        };
        for &(name, mem, cpu, procs, list) in SOLO {
            add(&mut items, name, "", mem, cpu * 0.55, procs, codes(list), false, false, true);
        }
        for (i, &(name, mem, cpu, procs, list)) in TRANSIENT.iter().enumerate() {
            add(&mut items, name, "", mem, cpu, procs, codes(list), false, true, i % 3 == 0);
        }
        for &(name, mem) in HELPERS {
            add(&mut items, name, "", mem, 0.05, 1, Vec::new(), true, false, true);
        }
        for (i, &(svc, list)) in SERVICES.iter().enumerate() {
            let mem = 6.0 + 40.0 * crate::util::hash2(i as i32, 3, 77).powi(2);
            add(&mut items, "svchost.exe", svc, mem, 0.05, 1, codes(list), true, false, true);
        }
        Demo { rng, items, time: 0.0, seq: 0 }
    }

    /// Zamanı `dt` saniye ilerletip yeni bir görüntü üretir.
    pub fn step(&mut self, dt: f32) -> Snapshot {
        self.time += dt;
        let warm = self.seq > 0;
        let turkish = super::is_turkish();
        let mut entries = Vec::with_capacity(self.items.len());
        let (mut cpu_total, mut mem_total, mut procs, mut conns_total) = (1.5f32, 1200.0f32, 46u32, 0u32);
        for it in &mut self.items {
            if it.transient && warm && self.rng.chance(dt / 26.0) {
                it.alive = !it.alive;
            }
            if !it.alive {
                continue;
            }
            // İşlemci: taban değerin çevresinde gezinir, ara sıra sıçrar.
            if !it.school && self.rng.chance(dt / 200.0) {
                it.spike = self.rng.range(4.0, 14.0);
            }
            it.spike *= (-dt / 4.0).exp();
            let wander = 0.3 + 0.9 * self.rng.f32();
            let target = it.cpu_base * wander + it.spike;
            it.cpu += (target - it.cpu) * 0.55;
            it.mem *= 1.0 + self.rng.sym() * 0.006;

            let conns: u32 = it.countries.iter().map(|c| c.1).sum();
            let mut fresh = Vec::new();
            if warm && conns > 0 && self.rng.chance((dt * 0.05 * (conns as f32).sqrt()).min(0.6)) {
                let mut pick = self.rng.below(conns as usize) as i64;
                for (code, n) in &it.countries {
                    pick -= *n as i64;
                    if pick < 0 {
                        fresh.push(*code);
                        break;
                    }
                }
            }
            let key_stem = stem(it.name);
            let svchost = key_stem == "svchost";
            let detail = if svchost { it.service.to_string() } else { friendly(&key_stem).map(|(tr, en)| if turkish { tr } else { en }).unwrap_or("").to_string() };
            cpu_total += it.cpu;
            mem_total += it.mem;
            procs += it.procs;
            conns_total += conns;
            entries.push(ProcEntry {
                key: if svchost { format!("svchost.exe#{}", it.pid) } else { key_stem.clone() },
                name: it.name.to_string(),
                detail,
                category: if svchost { Category::SystemHost } else { categorize(&key_stem) },
                school: it.school,
                mem_mb: it.mem,
                cpu: it.cpu.max(0.0),
                procs: it.procs,
                pid: it.pid,
                conns,
                countries: it.countries.clone(),
                fresh,
            });
        }
        self.seq += 1;
        Snapshot { entries, cpu_total: cpu_total.min(100.0), mem_used_gb: mem_total / 1024.0, mem_total_gb: 48.0, proc_count: procs, conn_count: conns_total }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_snapshots_are_consistent() {
        let mut d = Demo::new(7);
        for _ in 0..40 {
            let s = d.step(1.5);
            assert!(s.entries.len() > 80);
            assert!(s.cpu_total >= 0.0 && s.cpu_total <= 100.0);
            let mut keys: Vec<&str> = s.entries.iter().map(|e| e.key.as_str()).collect();
            keys.sort();
            let n = keys.len();
            keys.dedup();
            assert_eq!(n, keys.len(), "anahtarlar tekrarsız olmalı");
            for e in &s.entries {
                assert!(e.mem_mb > 0.0 && e.cpu >= 0.0);
                assert_eq!(e.conns, e.countries.iter().map(|c| c.1).sum::<u32>());
            }
        }
    }
}
