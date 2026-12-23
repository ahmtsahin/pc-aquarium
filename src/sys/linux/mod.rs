//! Linux katmanı: Windows'ta Win32'nin, macOS'ta `macos.m`'nin yaptığı işler burada toplanır.
//!
//! * `procfs`: süreçler ve TCP bağlantıları (`/proc`).
//! * `gpu` ve `nvml`: ekran kartının yükü, belleği ve onu kullanan programlar (AMD, NVIDIA).
//! * `x11`: ekranlar, masaüstü katmanı, imleç (X11; Wayland oturumlarında XWayland).
//! * `dbus` ve `tray`: sistem tepsisi simgesi ve menüsü.
//! * `plasma`: KDE Plasma'da masaüstünün, altındaki akvaryumu gösterecek biçimde saydamlaştırılması.
//!
//! Bu dosyada küçük yardımcılar durur: yerel saat, bellek, ileti kutusu, Resimler klasörü,
//! sistemin yazı tipi ve kapanma sinyalleri.

pub mod dbus;
pub mod gpu;
mod nvml;
pub mod plasma;
pub mod procfs;
pub mod tray;
pub mod x11;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

static QUIT: AtomicBool = AtomicBool::new(false);

extern "C" fn on_signal(_signal: libc::c_int) {
    // İkinci sinyal beklemez: olay döngüsü yanıt vermiyorsa süreç yine de sonlanabilmeli.
    if QUIT.swap(true, Ordering::Relaxed) {
        unsafe { libc::_exit(130) };
    }
}

/// Sürecin sonlandırılması istendiğinde (`kill`, uçbirimde Ctrl+C, oturumun kapanması) hemen ölmek
/// yerine olağan yoldan kapanılır: duvar kâğıdı modunda masaüstü eski hâline döndürülür.
/// Sinyal yalnızca not edilir; olay döngüsü `quit_requested` ile sorar.
pub fn watch_signals() {
    let handler = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
    for signal in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
        unsafe {
            // Yok sayılması istenmiş bir sinyal (`nohup` ile başlatılan süreçte SIGHUP) yok
            // sayılmayı sürdürür.
            if libc::signal(signal, handler) == libc::SIG_IGN {
                libc::signal(signal, libc::SIG_IGN);
            }
        }
    }
}

pub fn quit_requested() -> bool {
    QUIT.load(Ordering::Relaxed)
}

/// Yerel saat: (yıl, ay, gün, saat, dakika, saniye).
pub fn local_time() -> (u16, u16, u16, u16, u16, u16) {
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let now = unsafe { libc::time(std::ptr::null_mut()) };
    if unsafe { libc::localtime_r(&now, &mut tm) }.is_null() {
        return (1970, 1, 1, 0, 0, 0);
    }
    ((tm.tm_year + 1900) as u16, (tm.tm_mon + 1) as u16, tm.tm_mday as u16, tm.tm_hour as u16, tm.tm_min as u16, tm.tm_sec as u16)
}

/// Bu sürecin bellek kullanımı: (bellekte duran, yalnızca kendisine ait), MB.
pub fn process_memory_mb() -> (f32, f32) {
    let page = procfs::page_size() as f32 / 1048576.0;
    procfs::statm("/proc/self/statm").map(|(resident, shared)| (resident as f32 * page, resident.saturating_sub(shared) as f32 * page)).unwrap_or((0.0, 0.0))
}

/// İletiyi masaüstünün ileti kutusuyla gösterir (zenity, kdialog ya da xmessage; hangisi varsa).
/// Uçbirimden çalıştırıldıysa ileti zaten orada yazılıdır, kutu açılmaz.
pub fn message_box(text: &str, error: bool) {
    if unsafe { libc::isatty(libc::STDERR_FILENO) } != 0 {
        return;
    }
    let tries: [(&str, Vec<&str>); 3] = [
        ("zenity", vec![if error { "--error" } else { "--info" }, "--title=PC Aquarium", "--no-markup", "--no-wrap", "--text", text]),
        ("kdialog", vec!["--title", "PC Aquarium", if error { "--error" } else { "--msgbox" }, text]),
        ("xmessage", vec!["-center", text]),
    ];
    for (program, args) in tries {
        // Program yoksa sıradaki denenir; açıldıysa kapanması beklenir.
        if let Ok(mut child) = Command::new(program).args(&args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
            let _ = child.wait();
            return;
        }
    }
}

/// `user-dirs.dirs` dosyasındaki bir klasör: `XDG_PICTURES_DIR="$HOME/Resimler"`.
fn user_dir(text: &str, key: &str, home: &Path) -> Option<PathBuf> {
    for line in text.lines() {
        let Some(value) = line.trim().strip_prefix(key).and_then(|rest| rest.trim_start().strip_prefix('=')) else { continue };
        let value = value.trim().trim_matches('"');
        let path = match value.strip_prefix("$HOME") {
            Some(tail) => home.join(tail.trim_start_matches('/')),
            None => PathBuf::from(value),
        };
        // Ev klasörünün kendisi yazılıysa o klasör kapatılmış demektir.
        if path.is_absolute() && path != home {
            return Some(path);
        }
    }
    None
}

/// Resimler klasörü, masaüstünün dilindeki adıyla (`~/Resimler`, `~/Bilder`); yoksa `~/Pictures`.
pub fn pictures_dir() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home.join(".config"));
    let named = std::fs::read_to_string(config.join("user-dirs.dirs")).ok().and_then(|text| user_dir(&text, "XDG_PICTURES_DIR", &home));
    Some(named.unwrap_or_else(|| home.join("Pictures")))
}

/// Yazı tipi kataloğuna (fontconfig) bir yazı tipi sorar: (dosya, koleksiyondaki sırası).
fn fc_match(pattern: &str) -> Option<(PathBuf, u32)> {
    let out = Command::new("fc-match").args(["-f", "%{file}\n%{index}\n", pattern]).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    let mut lines = text.lines();
    let file = PathBuf::from(lines.next()?.trim());
    // Değişken yazı tiplerinde sıranın üst yarısı biçimin numarasıdır; koleksiyondaki yüz alt yarısındadır.
    let index = lines.next().and_then(|l| l.trim().parse::<u32>().ok()).unwrap_or(0) & 0xFFFF;
    file.is_absolute().then_some((file, index))
}

/// Sistemin genel amaçlı (sans-serif) yazı tipi: masaüstünde ne kuruluysa ve ne seçiliyse o.
/// Kalını ayrı bir dosya değilse (tek dosyalık değişken yazı tipi) `None`: kalın yerine de
/// normali kullanılır. Katalog bir kez sorulur.
pub fn system_font(bold: bool) -> Option<(PathBuf, u32)> {
    static FOUND: OnceLock<[Option<(PathBuf, u32)>; 2]> = OnceLock::new();
    let found = FOUND.get_or_init(|| {
        let regular = fc_match("sans-serif");
        let bold = fc_match("sans-serif:bold").filter(|b| Some(b) != regular.as_ref());
        [regular, bold]
    });
    found[bold as usize].clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_reads_a_plausible_local_time() {
        let t = local_time();
        assert!(t.0 >= 2024 && (1..=12).contains(&t.1) && (1..=31).contains(&t.2));
        assert!(t.3 < 24 && t.4 < 60 && t.5 <= 60);
    }

    #[test]
    fn own_memory_is_measured() {
        let (resident, private) = process_memory_mb();
        assert!(resident > 0.5, "bellekte duran {resident} MB");
        assert!(private > 0.0 && private <= resident);
    }

    #[test]
    fn the_pictures_folder_follows_the_desktop_language() {
        let home = Path::new("/home/ayse");
        let text = "# This file is written by xdg-user-dirs-update\nXDG_DESKTOP_DIR=\"$HOME/Masaüstü\"\nXDG_PICTURES_DIR=\"$HOME/Resimler\"\nXDG_VIDEOS_DIR=\"$HOME/Videolar\"\n";
        assert_eq!(user_dir(text, "XDG_PICTURES_DIR", home), Some(PathBuf::from("/home/ayse/Resimler")));
        // Tam yol olduğu gibi alınır.
        assert_eq!(user_dir("XDG_PICTURES_DIR=\"/veri/resimler\"\n", "XDG_PICTURES_DIR", home), Some(PathBuf::from("/veri/resimler")));
        // Kapatılmış (ev klasörünü gösteren) ya da hiç yazılmamış klasör yok sayılır.
        assert_eq!(user_dir("XDG_PICTURES_DIR=\"$HOME/\"\n", "XDG_PICTURES_DIR", home), None);
        assert_eq!(user_dir("XDG_MUSIC_DIR=\"$HOME/Müzik\"\n", "XDG_PICTURES_DIR", home), None);
        assert_eq!(user_dir("", "XDG_PICTURES_DIR", home), None);
    }
}
