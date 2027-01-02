//! Kalıcı ayarlar ve Windows açılışında başlatma.
//!
//! Ayarlar `%APPDATA%\PC Aquarium\settings.txt` dosyasında, `anahtar=değer` satırları olarak durur.
//! Açılışta başlatma, Windows'un bu iş için ayırdığı kullanıcıya özel kayıt anahtarına
//! (HKCU\...\Run) tek bir değer yazar; yönetici izni gerekmez.

use crate::hud::{self, Labels};
use crate::lang::Lang;
use crate::scene::place::Place;
use crate::sys::screens::Choice;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub labels: Labels,
    pub panel: bool,
    /// Panelin yeri (bkz. `hud::HOME`).
    pub panel_at: (f32, f32),
    /// Elle seçilmiş gün saati (0 sabah .. 3 gece); `None` = bilgisayarın saati.
    pub tod: Option<usize>,
    /// The background.
    pub place: Place,
    /// Elle seçilmiş dil; `None` = Windows'un dili.
    pub lang: Option<Lang>,
    /// Duvar kâğıdının ve tam ekranın gösterileceği ekran: biri ya da hepsi.
    pub screen: Choice,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { labels: Labels::Big, panel: true, panel_at: hud::HOME, tod: None, place: Place::Reef, lang: None, screen: Choice::default() }
    }
}

#[cfg(windows)]
fn path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join("PC Aquarium").join("settings.txt"))
}

#[cfg(target_os = "macos")]
fn path() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|p| PathBuf::from(p).join("Library").join("Application Support").join("PC Aquarium").join("settings.txt"))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn path() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")))
        .map(|p| p.join("pc-aquarium").join("settings.txt"))
}

/// Ayar dosyasının durduğu klasör (uygulamanın öteki küçük dosyaları da buraya yazılır).
#[cfg(target_os = "linux")]
pub fn folder() -> Option<PathBuf> {
    path().and_then(|p| p.parent().map(|dir| dir.to_path_buf()))
}

/// Panelin yeri, dosyadaki yazılışıyla: soldan ve üstten payı (0..1), virgülle ayrılmış.
pub fn parse_place(text: &str) -> Option<(f32, f32)> {
    let (x, y) = text.split_once(',')?;
    let part = |t: &str| t.trim().parse::<f32>().ok().filter(|v| (0.0..=1.0).contains(v));
    Some((part(x)?, part(y)?))
}

impl Settings {
    pub fn parse(text: &str) -> Settings {
        let mut s = Settings::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else { continue };
            let value = value.trim();
            match key.trim() {
                "labels" => {
                    s.labels = match value {
                        "all" => Labels::All,
                        "off" => Labels::Off,
                        _ => Labels::Big,
                    }
                }
                "panel" => s.panel = value != "0",
                "panel_at" => s.panel_at = parse_place(value).unwrap_or(hud::HOME),
                "time" => s.tod = value.parse::<usize>().ok().filter(|i| *i < 4),
                "scene" => s.place = Place::from_key(value).unwrap_or_default(),
                "lang" => s.lang = Lang::from_code(value),
                "screen" => s.screen = Choice::parse(value).unwrap_or_default(),
                _ => {}
            }
        }
        s
    }

    pub fn to_text(&self) -> String {
        let labels = match self.labels {
            Labels::Big => "big",
            Labels::All => "all",
            Labels::Off => "off",
        };
        let tod = self.tod.map(|i| i.to_string()).unwrap_or_else(|| "auto".to_string());
        let lang = self.lang.map(|l| l.code()).unwrap_or("auto");
        let (x, y) = self.panel_at;
        format!("labels={labels}\npanel={}\npanel_at={x},{y}\ntime={tod}\nscene={}\nlang={lang}\nscreen={}\n", if self.panel { 1 } else { 0 }, self.place.key(), self.screen.to_text())
    }

    /// Dosya yoksa ya da okunamıyorsa varsayılanlar.
    pub fn load() -> Settings {
        path().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| Settings::parse(&t)).unwrap_or_default()
    }

    pub fn save(&self) {
        if let Some(p) = path() {
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(p, self.to_text());
        }
    }
}

#[cfg(windows)]
mod reg {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::System::Registry::*;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    pub fn read(subkey: &str, name: &str) -> Option<String> {
        let mut buf = vec![0u16; 1024];
        let mut bytes = (buf.len() * 2) as u32;
        let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, wide(subkey).as_ptr(), wide(name).as_ptr(), RRF_RT_REG_SZ, null_mut(), buf.as_mut_ptr() as *mut _, &mut bytes) };
        if r != 0 {
            return None;
        }
        let len = (bytes as usize / 2).min(buf.len());
        let text = String::from_utf16_lossy(&buf[..len]);
        Some(text.trim_end_matches('\0').to_string())
    }

    pub fn write(subkey: &str, name: &str, value: &str) -> Result<(), String> {
        unsafe {
            let mut key: HKEY = null_mut();
            let r = RegCreateKeyExW(HKEY_CURRENT_USER, wide(subkey).as_ptr(), 0, null(), REG_OPTION_NON_VOLATILE, KEY_SET_VALUE, null(), &mut key, null_mut());
            if r != 0 {
                return Err(text2!("kayıt anahtarı açılamadı (hata {})", "could not open the registry key (error {})", r));
            }
            let data = wide(value);
            let r = RegSetValueExW(key, wide(name).as_ptr(), 0, REG_SZ, data.as_ptr() as *const u8, (data.len() * 2) as u32);
            RegCloseKey(key);
            if r != 0 {
                return Err(text2!("kayıt değeri yazılamadı (hata {})", "could not write the registry value (error {})", r));
            }
        }
        Ok(())
    }

    pub fn delete(subkey: &str, name: &str) -> Result<(), String> {
        unsafe {
            let mut key: HKEY = null_mut();
            let r = RegOpenKeyExW(HKEY_CURRENT_USER, wide(subkey).as_ptr(), 0, KEY_SET_VALUE, &mut key);
            if r != 0 {
                // Anahtar yoksa silinecek bir şey de yoktur.
                return if r == 2 { Ok(()) } else { Err(text2!("kayıt anahtarı açılamadı (hata {})", "could not open the registry key (error {})", r)) };
            }
            let r = RegDeleteValueW(key, wide(name).as_ptr());
            RegCloseKey(key);
            if r != 0 && r != 2 {
                return Err(text2!("kayıt değeri silinemedi (hata {})", "could not delete the registry value (error {})", r));
            }
        }
        Ok(())
    }

    pub fn delete_key(subkey: &str) {
        unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, wide(subkey).as_ptr()) };
    }
}

#[cfg(windows)]
const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
#[cfg(windows)]
const RUN_NAME: &str = "PC Aquarium";

/// Windows açılışında (duvar kâğıdı olarak) başlatılıyor mu?
#[cfg(windows)]
pub fn autostart_enabled() -> bool {
    reg::read(RUN_KEY, RUN_NAME).is_some()
}

/// Açılışta başlatmayı açar ya da kapatır. Kayıt, uygulamanın o anki konumunu gösterir.
#[cfg(windows)]
pub fn set_autostart(on: bool) -> Result<(), String> {
    if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        reg::write(RUN_KEY, RUN_NAME, &format!("\"{}\" --wallpaper", exe.display()))
    } else {
        reg::delete(RUN_KEY, RUN_NAME)
    }
}

/// Tanılama: kayıt defteri okuma/yazma/silme zinciri, atılacak ayrı bir anahtar üstünde denenir.
#[cfg(windows)]
pub fn registry_selftest() -> Result<(), String> {
    const KEY: &str = "Software\\PcAquariumSelfTest";
    let value = "\"C:\\Örnek Klasör\\pc-aquarium.exe\" --wallpaper";
    reg::write(KEY, "deneme", value)?;
    let back = reg::read(KEY, "deneme");
    reg::delete(KEY, "deneme")?;
    let gone = reg::read(KEY, "deneme").is_none();
    reg::delete_key(KEY);
    if back.as_deref() != Some(value) {
        return Err(text2!("yazılan değer geri okunamadı: {:?}", "the written value could not be read back: {:?}", back));
    }
    if !gone {
        return Err(super::tr("değer silinmedi", "the value was not deleted").to_string());
    }
    // Olmayan bir değeri silmek hata sayılmamalı.
    reg::delete(KEY, "deneme")
}

#[cfg(target_os = "macos")]
const LAUNCH_AGENT_LABEL: &str = "com.pcaquarium.app";

#[cfg(target_os = "macos")]
fn launch_agent_path() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|p| PathBuf::from(p).join("Library").join("LaunchAgents").join(format!("{LAUNCH_AGENT_LABEL}.plist")))
}

#[cfg(target_os = "macos")]
fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(target_os = "macos")]
fn launch_agent_plist(exe: &str) -> String {
    let escaped = xml_escape(exe);
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
<plist version=\"1.0\">\n\
<dict>\n\
\t<key>Label</key>\n\
\t<string>{LAUNCH_AGENT_LABEL}</string>\n\
\t<key>ProgramArguments</key>\n\
\t<array>\n\
\t\t<string>{escaped}</string>\n\
\t\t<string>--wallpaper</string>\n\
\t</array>\n\
\t<key>EnvironmentVariables</key>\n\
\t<dict>\n\
\t\t<key>MallocSpaceEfficient</key>\n\
\t\t<string>1</string>\n\
\t</dict>\n\
\t<key>RunAtLoad</key>\n\
\t<true/>\n\
</dict>\n\
</plist>\n"
    )
}

#[cfg(target_os = "macos")]
pub fn autostart_enabled() -> bool {
    launch_agent_path().map(|p| p.is_file()).unwrap_or(false)
}

#[cfg(target_os = "macos")]
pub fn set_autostart(on: bool) -> Result<(), String> {
    let path = launch_agent_path().ok_or_else(|| super::tr("Ev klasörü bulunamadı", "Could not find home directory").to_string())?;
    if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let content = launch_agent_plist(&exe.display().to_string());
        std::fs::write(&path, content).map_err(|e| e.to_string())
    } else {
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

/// Linux'ta oturum açılışında başlatılacak programlar, masaüstünün `autostart` klasöründeki
/// `.desktop` dosyalarıdır.
#[cfg(target_os = "linux")]
fn autostart_path() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")))
        .map(|p| p.join("autostart").join("pc-aquarium.desktop"))
}

/// `.desktop` dosyasının `Exec` satırı için bir sözcüğü tırnağa alır. Tırnak içinde çift tırnak,
/// ters tırnak, dolar ve ters bölü işaretlerinin önüne ters bölü gelir; dosyadaki her ters bölü de
/// ayrıca ikilenir. Yüzde işareti alan kodlarının (`%f`, `%u`) başıdır, o da ikilenir. Satır sonu
/// gibi denetim karakterleri yazılamaz.
#[cfg(any(target_os = "linux", test))]
fn exec_quote(word: &str) -> Option<String> {
    let mut out = String::with_capacity(word.len() + 8);
    out.push('"');
    for ch in word.chars() {
        match ch {
            '"' | '`' | '$' => {
                out.push_str("\\\\");
                out.push(ch);
            }
            '\\' => out.push_str("\\\\\\\\"),
            '%' => out.push_str("%%"),
            c if c.is_control() => return None,
            c => out.push(c),
        }
    }
    out.push('"');
    Some(out)
}

/// Açılışta başlatma dosyasının içeriği.
#[cfg(any(target_os = "linux", test))]
fn autostart_entry(exe: &str) -> Option<String> {
    Some(format!(
        "[Desktop Entry]\nType=Application\nName=PC Aquarium\nComment=Every running program is a fish\nComment[tr]=Çalışan her program bir balık\nExec={} --wallpaper\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
        exec_quote(exe)?
    ))
}

/// Dosya var ve (masaüstünün ayarlarından) kapatılmamış mı?
#[cfg(any(target_os = "linux", test))]
fn autostart_entry_active(text: &str) -> bool {
    !text.lines().any(|l| matches!(l.trim(), "Hidden=true" | "X-GNOME-Autostart-enabled=false"))
}

#[cfg(target_os = "linux")]
pub fn autostart_enabled() -> bool {
    autostart_path().and_then(|p| std::fs::read_to_string(p).ok()).is_some_and(|text| autostart_entry_active(&text))
}

#[cfg(target_os = "linux")]
pub fn set_autostart(on: bool) -> Result<(), String> {
    let path = autostart_path().ok_or_else(|| super::tr("Ev klasörü bulunamadı", "Could not find the home directory").to_string())?;
    if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let entry = autostart_entry(&exe.display().to_string()).ok_or_else(|| super::tr("Programın yolu açılış dosyasına yazılamıyor", "The program's path cannot be written to the autostart file").to_string())?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(&path, entry).map_err(|e| e.to_string())
    } else {
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn autostart_enabled() -> bool {
    false
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn set_autostart(_on: bool) -> Result<(), String> {
    Err(super::tr("bu işletim sisteminde yok", "not available on this operating system").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_a_round_trip() {
        for s in [
            Settings::default(),
            Settings { labels: Labels::All, panel: false, panel_at: (0.0, 1.0), tod: Some(3), place: Place::Deep, lang: Some(Lang::En), screen: Choice::All },
            Settings { labels: Labels::Off, panel: true, panel_at: (0.3333, 0.0478), tod: Some(0), place: Place::Kelp, lang: Some(Lang::Tr), screen: Choice::One(2) },
        ] {
            assert_eq!(Settings::parse(&s.to_text()), s);
        }
        // Her dil kendi koduyla yazılıp okunur.
        for lang in crate::lang::ALL {
            let s = Settings { lang: Some(lang), ..Settings::default() };
            assert!(s.to_text().contains(&format!("lang={}", lang.code())));
            assert_eq!(Settings::parse(&s.to_text()), s);
        }
        // Eski sürümün yazdığı dosyada ekran satırı yoktur: ana ekran. The same for the background: the reef.
        // Panelin yeri de yoktur: sağ üst köşe.
        let old = Settings::parse("labels=off\npanel=1\ntime=0\nlang=en\n");
        assert_eq!((old.screen, old.place, old.panel_at), (Choice::One(1), Place::Reef, hud::HOME));
    }

    #[test]
    fn damaged_settings_fall_back_to_defaults() {
        assert_eq!(Settings::parse(""), Settings::default());
        assert_eq!(Settings::parse("labels\ntime=99\npanel=yes\nlang=xx\nscreen=sol\nscene=moon\nunknown=1"), Settings::default());
        for bad in ["", "0.5", "sol,üst", "1.5,0", "0,-0.1", "nan,0", "0,inf"] {
            assert_eq!(Settings::parse(&format!("panel_at={bad}\n")), Settings::default(), "{bad}");
        }
        // Tanınan satırlar, bozuk satırların yanında da okunur.
        assert_eq!(Settings::parse("çöp\npanel=0\n").panel, false);
    }

    #[test]
    fn the_autostart_entry_quotes_the_program_path() {
        // Olağan bir yol: tırnak içinde, olduğu gibi.
        let entry = autostart_entry("/home/ayse/Programlar/PC Aquarium/pc-aquarium").unwrap();
        assert!(entry.starts_with("[Desktop Entry]\nType=Application\n"));
        assert!(entry.contains("\nExec=\"/home/ayse/Programlar/PC Aquarium/pc-aquarium\" --wallpaper\n"));
        assert!(entry.ends_with("\n"));
        // Özel işaretler: tırnak, dolar ve ters tırnak ikişer ters bölüyle, ters bölünün kendisi dört
        // ters bölüyle, yüzde iki yüzdeyle yazılır.
        assert_eq!(exec_quote("/a b/$x`y\"z").as_deref(), Some("\"/a b/\\\\$x\\\\`y\\\\\"z\""));
        assert_eq!(exec_quote("/c\\d/50%").as_deref(), Some("\"/c\\\\\\\\d/50%%\""));
        // Satır sonu içeren bir yol yazılamaz.
        assert_eq!(exec_quote("/a\nb"), None);
        assert!(autostart_entry("/a\tb").is_none());
        // Masaüstünün ayarlarından kapatılmış dosya, yok sayılır.
        assert!(autostart_entry_active(&entry));
        assert!(!autostart_entry_active(&format!("{entry}Hidden=true\n")));
        assert!(!autostart_entry_active(&entry.replace("X-GNOME-Autostart-enabled=true", "X-GNOME-Autostart-enabled=false")));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_launch_agent_plist_escapes_special_characters() {
        let plist = launch_agent_plist("/Applications/PC & Aquarium/test<1>.app/Contents/MacOS/pc-aquarium");
        assert!(plist.contains("<string>com.pcaquarium.app</string>"));
        assert!(plist.contains("<string>/Applications/PC &amp; Aquarium/test&lt;1&gt;.app/Contents/MacOS/pc-aquarium</string>"));
        assert!(plist.contains("<string>--wallpaper</string>"));
        assert!(plist.contains("<key>MallocSpaceEfficient</key>"));
        assert!(plist.contains("<true/>"));
    }
}
