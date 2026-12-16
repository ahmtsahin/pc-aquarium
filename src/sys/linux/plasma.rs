//! KDE Plasma'da duvar kâğıdı: akvaryum, Plasma'nın masaüstünün içinden görünür.
//!
//! Plasma, masaüstü simgelerini ve duvar kâğıdını tek pencerede çizer. Akvaryum o pencerenin
//! üstünde durursa simgeleri örter, altında durursa duvar kâğıdının arkasında kalır. Bu yüzden
//! Plasma'ya, akvaryum sürdükçe hiçbir şey çizmeyen bir duvar kâğıdı türü tanıtılır (birkaç satır
//! QML) ve akvaryumun penceresi Plasma'nın masaüstünün altına konur: simgelerin arkasında akvaryum
//! görünür. İki pencereyi üst üste KWin çizer; bunu yapması için Plasma'nın penceresine azıcık
//! saydamlık verilir (bkz. `x11::see_through`).
//!
//! Akvaryumun kareleri böylece Plasma'dan geçmez: KWin onları, akvaryum en üstteyken nasıl
//! gösteriyorsa öyle gösterir. (İlk denemede duvar kâğıdı türü, akvaryum penceresinin görüntüsünü
//! Plasma'nın `WindowThumbnail` öğesiyle kendisi çiziyordu. Her kare için Plasma'nın da masaüstünü
//! yeniden çizmesi gerekiyordu ve NVIDIA'da balıklar takılarak yüzüyordu.)
//!
//! Sıra şöyledir:
//!
//! 1. Akvaryum her zamanki gibi masaüstünün üstünde açılır (simgeleri örterek) ve çizmeye başlar.
//! 2. Eklentinin dosyaları kullanıcının veri klasörüne yazılır ve Plasma'ya, akvaryumun durduğu
//!    ekranların duvar kâğıdını bu eklentiye çevirmesi söylenir (Plasma'nın betik arayüzü, D-Bus
//!    üstünden). O ekranların eski duvar kâğıdı türü eklentinin ayarlarına not edilir.
//! 3. Eklenti, akvaryumun çalıştığını görünce (aşağıdaki kilit) saydamlaşır. Plasma'nın penceresi
//!    gerçekten saydamlaşınca akvaryum onun altına iner ve simgeler ortaya çıkar. Saydamlaşmazsa
//!    eski duvar kâğıdı geri konur ve akvaryum üstte kalır. O ana dek akvaryum masaüstünü
//!    örttüğü için Plasma'nın duvar kâğıdındaki değişiklikler görünmez.
//! 4. Duvar kâğıdı modundan çıkılırken eski duvar kâğıdı geri konur; o çizilene dek akvaryum
//!    masaüstünün altında durmayı sürdürür.
//!
//! Akvaryum çalıştığı sürece bir dosyayı kilitli tutar. Süreç nasıl biterse bitsin (öldürüldü,
//! çöktü) sistem kilidi açar; eklenti bunu hemen görür ve birkaç saniye sonra eski duvar kâğıdına
//! kendisi döner. Oturum akvaryum sürerken kapandıysa bunu bir sonraki oturumda yapar. Geride
//! kalan bir şey varsa akvaryumun sonraki açılışı da toplar (`recover`).
//!
//! Pencereleri birleştiren KWin olduğu için birleştirme (compositing) açık olmalıdır: kapalıyken
//! akvaryum simgelerin üstünde durur (bkz. `wallpaper::arrange`). Yalnızca Plasma 5'in X11 oturumunda
//! kullanılır: Plasma 6 masaüstünü opak bir renkle temizler ve eklentileri başka biçimde kurar,
//! Wayland oturumunda da pencereler böyle dizilemez.

use super::dbus::{self, Bus, Writer};
use super::x11;
use crate::sys::screens::Rect;
use crate::sys::tr;
use std::fs::File;
use std::os::fd::AsRawFd;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Eklentinin Plasma'daki kimliği; klasörünün adı da budur.
pub const PLUGIN: &str = "com.pcaquarium.wallpaper";
/// Plasma'nın kabuğu ve betik arayüzü.
const SHELL: &str = "org.kde.plasmashell";
const SHELL_PATH: &str = "/PlasmaShell";
const SHELL_INTERFACE: &str = "org.kde.PlasmaShell";
/// Betiklerimizin yanıtı bu sözcükle başlar: betik motorunun hata iletilerinden böyle ayrılır.
const TAG: &str = "pcaq";

/// Oturum açılırken akvaryum Plasma'nın kabuğundan önce başlamış olabilir: kabuk bu kadar beklenir.
const SHELL_WAIT: Duration = Duration::from_secs(60);
/// Eklenti yüklenip masaüstünü saydamlaştırsın diye tanınan süre.
const CLEAR_WAIT: Duration = Duration::from_secs(8);
/// Eklenti saydamlaştığını belli ettikten sonra masaüstünün de öyle okunması bu kadar beklenir.
const TRUST_AFTER: Duration = Duration::from_millis(1500);
/// Eski duvar kâğıdı yeniden çizilsin diye tanınan süre.
const RETURN_WAIT: Duration = Duration::from_millis(1500);
/// Tek bir betik çağrısının yanıtı için tanınan süre.
const CALL_WAIT: Duration = Duration::from_secs(4);
/// Kilidi tutan bir akvaryum varsa (yeniden başlarken eskisi henüz kapanmamıştır) bu kadar beklenir.
const LOCK_WAIT: Duration = Duration::from_secs(15);

/// Masaüstünün en az bu kadarı saydamsa eklentimiz ekrandadır; gerisi simgeler ve araçlardır.
const CLEAR_ENOUGH: f32 = 0.1;
/// Masaüstünün en çok bu kadarı saydamsa eski duvar kâğıdı çizilmiştir.
const SOLID_ENOUGH: f32 = 0.01;

/// Akvaryum çalışırken kilitli duran dosya. Eklenti yerini ayarlarından öğrenir.
pub const LOCK_FILE: &str = "pc-aquarium-wallpaper.lock";

const METADATA: &str = include_str!("plasma/metadata.json");
const SETTINGS: &str = include_str!("plasma/main.xml");
const CONFIG_PAGE: &str = include_str!("plasma/config.qml");
const MAIN_5: &str = include_str!("plasma/main5.qml");
const TANK_5: &str = include_str!("plasma/tank5.qml");

/// Plasma'nın kuşağı: eklentinin dosyaları buna göre yazılır.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Generation {
    Five,
}

/// Masaüstü, akvaryumu kendi duvar kâğıdı olarak gösterebilen bir Plasma mı? `desktop` ve
/// `version`, `XDG_CURRENT_DESKTOP` ile `KDE_SESSION_VERSION` ortam değişkenleridir.
fn generation(desktop: &str, version: &str) -> Option<Generation> {
    if !desktop.split(':').any(|d| d.trim().eq_ignore_ascii_case("kde")) {
        return None;
    }
    match version.trim() {
        "5" => Some(Generation::Five),
        _ => None,
    }
}

fn session() -> Option<Generation> {
    generation(&std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(), &std::env::var("KDE_SESSION_VERSION").unwrap_or_default())
}

/// Bu oturumda akvaryum Plasma'nın duvar kâğıdı olarak gösterilebilir mi?
pub fn fits() -> bool {
    session().is_some() && !super::x11::is_xwayland()
}

// ---------------------------------------------------------------------------
// Betikler
// ---------------------------------------------------------------------------
//
// Plasma'nın betik motorunda (JavaScript) çalışırlar. Tek satırdırlar; eski duvar kâğıdını geri
// koyan betikte tek tırnak da yoktur, çünkü o, eklentinin çalıştırdığı kabuk komutuna da girer.

/// Betiklerin ortak başı: eklentinin kimliği ve masaüstleri (her ekranın, her etkinliğin kendi
/// masaüstü vardır).
fn head() -> String {
    format!("var id = \"{PLUGIN}\"; var ds = desktops(); ")
}

/// `d` masaüstünde eklentinin ayar grubunu seçer.
const GROUP: &str = "d.currentConfigGroup = [\"Wallpaper\", id, \"General\"];";
/// `d` masaüstünü, not edilmiş eski duvar kâğıdı türüne döndürür (not yoksa Plasma'nın olağan
/// türüne: resim).
const BACK: &str = "var p = d.readConfig(\"Previous\", \"\"); d.wallpaperPlugin = (p && p != id) ? p : \"org.kde.image\";";

/// Metni, çift tırnaklı bir JavaScript ya da QML dizesinin içine yazılabilecek hâle getirir.
fn quoted(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Akvaryum penceresinin (`rect`: ekran koordinatlarında) değdiği ekranların duvar kâğıdını
/// eklentiye çevirir; değmediği ekranlarda eklenti kalmışsa eski duvar kâğıdını geri koyar.
/// `lock` kilitli duran dosyadır, `token` bu isteğin numarası. Yanıt: çevrilen masaüstü sayısı.
fn host_script(rect: Rect, body: &str, lock: &str, token: u32) -> String {
    let (x, y, w, h) = rect;
    format!(
        "{head}var n = 0; for (var i = 0; i < ds.length; i++) {{ var d = ds[i]; if (d.screen < 0) {{ continue; }} var g = screenGeometry(d.screen); var over = g.x < {right} && g.x + g.width > {x} && g.y < {bottom} && g.y + g.height > {y}; var ours = d.wallpaperPlugin == id; {GROUP} if (!over) {{ if (ours) {{ {BACK} }} continue; }} if (!ours) {{ d.writeConfig(\"Previous\", d.wallpaperPlugin); }} d.writeConfig(\"Body\", \"{body}\"); d.writeConfig(\"Lock\", \"{lock}\"); d.writeConfig(\"Token\", {token}); d.wallpaperPlugin = id; n++; }} print(\"{TAG} hosted \" + n);",
        head = head(),
        right = x + w,
        bottom = y + h,
        lock = quoted(lock)
    )
}

/// Eklentinin göründüğü bütün masaüstlerini eski duvar kâğıdına döndürür. `only` verilmişse
/// yalnızca o numaralı isteği gösterenleri: araya giren yeni bir isteğe dokunulmaz. Yanıt:
/// döndürülen masaüstü sayısı.
fn restore_script(only: Option<&str>) -> String {
    let other = only.map(|token| format!(" if (d.readConfig(\"Token\", 0) != {token}) {{ continue; }}")).unwrap_or_default();
    format!("{head}var n = 0; for (var i = 0; i < ds.length; i++) {{ var d = ds[i]; if (d.wallpaperPlugin != id) {{ continue; }} {GROUP}{other} {BACK} n++; }} print(\"{TAG} restored \" + n);", head = head())
}

/// Uzun bir yanıtın (betik motorunun hata iletisi) başı.
fn brief(text: &str) -> String {
    let text = text.trim();
    if text.is_empty() {
        return tr("Plasma boş yanıt verdi", "Plasma gave an empty answer").to_string();
    }
    let mut out: String = text.chars().take(160).collect();
    if out.len() < text.len() {
        out.push('…');
    }
    out
}

/// Betiğin yanıtındaki sayı: "pcaq hosted 2" → 2. Yanıt beklenen biçimde değilse (betik motoru
/// hata iletisi döndürdüyse) o metin hata olarak verilir.
fn count(reply: &str, word: &str) -> Result<u32, String> {
    reply.trim().strip_prefix(TAG).and_then(|r| r.trim_start().strip_prefix(word)).and_then(|n| n.trim().parse().ok()).ok_or_else(|| brief(reply))
}

// ---------------------------------------------------------------------------
// Eklentinin dosyaları
// ---------------------------------------------------------------------------

/// Metnin kısa özeti (FNV-1a).
fn digest(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |hash, byte| (hash ^ byte as u64).wrapping_mul(0x0000_0100_0000_01b3))
}

/// Eklentinin, kendi başına eski duvar kâğıdına dönmek için çalıştırdığı kabuk komutu:
/// Plasma'ya geri koyma betiğini gönderir (hangi araç kuruluysa onunla). `@TOKEN@` yerine
/// eklenti, gösterdiği isteğin numarasını koyar.
fn go_back_command() -> String {
    let script = restore_script(Some("@TOKEN@"));
    format!("dbus-send --session --type=method_call --dest={SHELL} {SHELL_PATH} {SHELL_INTERFACE}.evaluateScript 'string:{script}' || gdbus call --session --dest {SHELL} --object-path {SHELL_PATH} --method {SHELL_INTERFACE}.evaluateScript '{script}'")
}

/// Asıl işi yapan QML dosyasının içeriği.
fn tank(generation: Generation) -> String {
    let text = match generation {
        Generation::Five => TANK_5,
    };
    text.replace("\r\n", "\n").replace("@GO_BACK@", &quoted(&go_back_command()))
}

/// Eklentinin dosyaları: (klasördeki yeri, içeriği). Sonuncusu asıl işi yapan dosyadır; adında
/// içeriğinin özeti durur. Plasma bir kez yüklediği QML dosyasını yeniden başlayana dek
/// bellekten kullanır: uygulamanın yeni sürümü dosyayı yeni adla yazar ve ayarlarda o adı
/// gösterir, böylece çalışan Plasma da yenisini yükler. `main.qml` yalnızca o dosyayı yükler.
fn files(generation: Generation) -> Vec<(String, String)> {
    let plain = |text: &str| text.replace("\r\n", "\n");
    let main = match generation {
        Generation::Five => MAIN_5,
    };
    let tank = tank(generation);
    vec![
        ("metadata.json".to_string(), plain(METADATA)),
        ("contents/config/main.xml".to_string(), plain(SETTINGS)),
        ("contents/ui/config.qml".to_string(), plain(CONFIG_PAGE)),
        ("contents/ui/main.qml".to_string(), plain(main)),
        (format!("contents/ui/tank-{:016x}.qml", digest(&tank)), tank),
    ]
}

/// Eklentinin klasörü: kullanıcının veri klasöründe, Plasma'nın duvar kâğıdı türlerini aradığı yer.
fn folder() -> Option<PathBuf> {
    let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local").join("share")))?;
    Some(data.join("plasma").join("wallpapers").join(PLUGIN))
}

/// Dosyaları yazar (değişmemiş olana dokunmaz) ve asıl işi yapan dosyanın adını döndürür.
fn install(generation: Generation) -> Result<String, String> {
    let folder = folder().ok_or_else(|| tr("ev klasörü bilinmiyor", "the home folder is not known").to_string())?;
    let files = files(generation);
    let body = files.last().and_then(|(place, _)| place.rsplit('/').next()).unwrap_or_default().to_string();
    for (place, text) in &files {
        let path = folder.join(place);
        if std::fs::read_to_string(&path).is_ok_and(|old| old == *text) {
            continue;
        }
        let written = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(&path, text));
        written.map_err(|e| format!("{}: {e}", path.display()))?;
    }
    // Önceki sürümlerden kalanlar: artık hiçbir ayar onları göstermeyecek.
    if let Ok(entries) = std::fs::read_dir(folder.join("contents").join("ui")) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("tank-") && name.ends_with(".qml") && name != body {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    Ok(body)
}

/// Plasma'nın duvar kâğıdı akvaryuma çevriliyken duran işaret dosyası (bkz. `recover`).
fn marker() -> Option<PathBuf> {
    crate::sys::settings::folder().map(|folder| folder.join("plasma-wallpaper"))
}

fn mark(on: bool) {
    let Some(path) = marker() else { return };
    if on {
        let _ = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(&path, PLUGIN));
    } else {
        let _ = std::fs::remove_file(&path);
    }
}

// ---------------------------------------------------------------------------
// Kilit: akvaryum çalışıyor mu?
// ---------------------------------------------------------------------------

/// Tutulan kilit. Dosya kapanınca (bilerek ya da süreç bittiği için) kilit açılır.
static HELD: Mutex<Option<File>> = Mutex::new(None);

/// Kilit dosyasının yeri: oturumun geçici klasörü, o yoksa ayarların klasörü.
fn lock_path() -> Option<PathBuf> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|p| p.is_absolute());
    runtime.or_else(crate::sys::settings::folder).map(|folder| folder.join(LOCK_FILE))
}

/// Dosyayı kilitler. Kilidi başkası tutuyorsa `Ok(None)`.
fn try_lock(path: &Path) -> std::io::Result<Option<File>> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let file = File::options().create(true).truncate(false).write(true).open(path)?;
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
        return Ok(Some(file));
    }
    let error = std::io::Error::last_os_error();
    if error.kind() == std::io::ErrorKind::WouldBlock {
        Ok(None)
    } else {
        Err(error)
    }
}

/// Kilidi alır ve dosyanın yerini döndürür. Başka bir akvaryum tutuyorsa bırakması beklenir;
/// vazgeçilirse `Ok(None)`.
fn hold_lock(cancel: &AtomicBool) -> Result<Option<String>, String> {
    let path = lock_path().ok_or_else(|| tr("ev klasörü bilinmiyor", "the home folder is not known").to_string())?;
    let deadline = Instant::now() + LOCK_WAIT;
    while !cancel.load(Ordering::Relaxed) {
        match try_lock(&path) {
            Ok(Some(file)) => {
                if let Ok(mut held) = HELD.lock() {
                    *held = Some(file);
                }
                return Ok(Some(path.to_string_lossy().into_owned()));
            }
            Ok(None) if Instant::now() >= deadline => return Err(tr("duvar kâğıdı olarak çalışan başka bir akvaryum var", "another aquarium is running as the wallpaper").to_string()),
            Ok(None) => pause(cancel, Duration::from_millis(100)),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        }
    }
    Ok(None)
}

/// Kilit bizde mi? Değilse Plasma'nın duvar kâğıdına dokunulmamıştır (ya da işi bitmiştir).
fn holds_lock() -> bool {
    HELD.lock().is_ok_and(|held| held.is_some())
}

fn release_lock() {
    if let Ok(mut held) = HELD.lock() {
        *held = None;
    }
}

/// Kilidin açılmasını bekleyen var mı? Bekleyen, eklentinin yardımcı sürecidir: eklenti akvaryumun
/// çalıştığını görmüş ve saydamlaşmıştır.
fn awaited() -> bool {
    let inode = HELD.lock().ok().and_then(|held| held.as_ref().and_then(|file| file.metadata().ok())).map(|data| data.ino());
    inode.is_some_and(|inode| std::fs::read_to_string("/proc/locks").is_ok_and(|locks| waits_on(&locks, inode)))
}

/// `/proc/locks` içeriğine göre `inode` numaralı dosyanın kilidini bekleyen bir süreç var mı?
/// Beklenen kilitler, tutulanın altına "->" ile yazılır.
fn waits_on(locks: &str, inode: u64) -> bool {
    let file = format!(":{inode}");
    locks.lines().any(|line| {
        let mut words = line.split_ascii_whitespace().skip(1);
        words.next() == Some("->") && words.next() == Some("FLOCK") && words.any(|word| word.ends_with(&file))
    })
}

// ---------------------------------------------------------------------------
// Plasma ile konuşma
// ---------------------------------------------------------------------------

/// Betiği Plasma'nın betik motorunda çalıştırır; yanıt, betiğin yazdıklarıdır.
fn evaluate(bus: &mut Bus, script: &str, wait: Duration) -> Result<String, String> {
    let mut w = Writer::new();
    w.string(script);
    let reply = bus.call_within(wait, SHELL, SHELL_PATH, SHELL_INTERFACE, "evaluateScript", "s", w.buf)?;
    Ok(reply.reader().string().unwrap_or("").to_string())
}

/// Plasma'nın kabuğu veri yolunda mı?
fn shell_runs(bus: &mut Bus) -> bool {
    let mut w = Writer::new();
    w.string(SHELL);
    bus.call_within(Duration::from_secs(2), dbus::BUS, dbus::BUS_PATH, dbus::BUS, "NameHasOwner", "s", w.buf).ok().and_then(|m| m.reader().u32()).is_some_and(|owned| owned != 0)
}

/// Plasma'yı eski duvar kâğıdına döndürür. Kabuk çalışmıyorsa (oturum kapanıyorsa) yapılamaz:
/// işaret dosyası durur ve iş bir sonraki açılışa ya da eklentinin kendisine kalır.
fn restore() -> bool {
    let Ok(mut bus) = Bus::session() else { return false };
    let done = shell_runs(&mut bus) && evaluate(&mut bus, &restore_script(None), CALL_WAIT).is_ok_and(|reply| count(&reply, "restored").is_ok());
    if done {
        mark(false);
    }
    done
}

/// `wait` kadar bekler; vazgeçildiyse hemen döner.
fn pause(cancel: &AtomicBool, wait: Duration) {
    let until = Instant::now() + wait;
    while !cancel.load(Ordering::Relaxed) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Her istekte değişen, sıfır olmayan bir numara.
fn fresh_token() -> u32 {
    static START: OnceLock<u32> = OnceLock::new();
    static ISSUED: AtomicU32 = AtomicU32::new(0);
    // Başlangıç her çalışmada başkadır (saat ve süreç numarası); sonrakiler sırayla gelir.
    let start = *START.get_or_init(|| SystemTime::now().duration_since(UNIX_EPOCH).map(|t| t.subsec_nanos() ^ t.as_secs() as u32).unwrap_or(0) ^ std::process::id().rotate_left(16));
    // 1 ile 2^31 - 1 arası: ayar dosyasında işaretli tam sayı olarak da okunabilir.
    ((start as u64 + ISSUED.fetch_add(1, Ordering::Relaxed) as u64) % 0x7FFF_FFFF) as u32 + 1
}

/// Plasma'nın duvar kâğıdını eklentiye çevirir ve masaüstünün saydamlaşmasını bekler.
fn host(rect: Rect, body: &str, cancel: &AtomicBool) -> Result<(), String> {
    let Some(lock) = hold_lock(cancel)? else { return Ok(()) };
    mark(true);
    let mut bus = Bus::session()?;
    let script = host_script(rect, body, &lock, fresh_token());
    // Kabuk ve akvaryumun durduğu ekranın masaüstü ortaya çıkana dek denenir (oturum açılırken
    // kabuk yanıt vermekte de gecikebilir).
    let deadline = Instant::now() + SHELL_WAIT;
    let mut trouble = None;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Ok(());
        }
        if shell_runs(&mut bus) {
            // Önce, önceki bir çalışmadan kalmış olabilecek eklenti kaldırılır: Plasma eklentiyi
            // (dosyalarının şimdiki hâliyle) baştan yüklesin. Akvaryum bu sırada masaüstünün
            // üstünde olduğundan değişiklik görünmez.
            let asked = evaluate(&mut bus, &restore_script(None), CALL_WAIT).and_then(|reply| count(&reply, "restored")).and_then(|_| evaluate(&mut bus, &script, CALL_WAIT)).and_then(|reply| count(&reply, "hosted"));
            match asked {
                Ok(desktops) if desktops > 0 => break,
                Ok(_) => trouble = None,
                Err(e) => trouble = Some(e),
            }
        }
        if Instant::now() >= deadline {
            return Err(trouble.unwrap_or_else(|| tr("Plasma'nın masaüstü bulunamadı", "Plasma's desktop was not found").to_string()));
        }
        pause(cancel, Duration::from_secs(2));
    }
    // Masaüstü saydamlaşmadan akvaryum altına inerse görünmez olurdu: pencerenin kendisine
    // bakılır. Ekran kartı sürücüsü pencerenin içeriğini olduğu gibi vermiyorsa eklentinin
    // belirtisi (kilidi beklemesi) yeter.
    let deadline = Instant::now() + CLEAR_WAIT;
    let mut seen = None;
    while !cancel.load(Ordering::Relaxed) {
        if x11::plasma_clear_share(rect).is_some_and(|share| share >= CLEAR_ENOUGH) {
            return Ok(());
        }
        if awaited() && seen.get_or_insert_with(Instant::now).elapsed() >= TRUST_AFTER {
            note!("duvar kâğıdı: Plasma'nın masaüstünün saydamlaştığı görülemedi; akvaryum görünmüyorsa --wallpaper-strategy above deneyin", "wallpaper: could not confirm that Plasma's desktop is see-through; if the aquarium does not show, try --wallpaper-strategy above");
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(tr("Plasma'nın masaüstü saydamlaşmadı", "Plasma's desktop did not become see-through").to_string());
        }
        pause(cancel, Duration::from_millis(100));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Durum
// ---------------------------------------------------------------------------

/// Akvaryumun Plasma'daki durumu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    /// Plasma'dan bir şey istenmedi.
    Idle,
    /// Plasma'nın duvar kâğıdı çevriliyor; masaüstünün saydamlaşması bekleniyor.
    Trying,
    /// Plasma'nın masaüstü saydam: akvaryum altına inebilir.
    Clear,
    /// Olmadı: eski duvar kâğıdı geri kondu, akvaryum masaüstünün üstünde kalır.
    Failed,
}

static STATE: AtomicU8 = AtomicU8::new(0);
static REASON: Mutex<String> = Mutex::new(String::new());
static JOB: Mutex<Option<Job>> = Mutex::new(None);

/// Plasma ile konuşan iş parçacığı ve hangi pencere için çalıştığı.
struct Job {
    window: u32,
    rect: Rect,
    cancel: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

fn set(state: State) {
    STATE.store(state as u8, Ordering::Relaxed);
}

pub fn state() -> State {
    match STATE.load(Ordering::Relaxed) {
        1 => State::Trying,
        2 => State::Clear,
        3 => State::Failed,
        _ => State::Idle,
    }
}

/// `Failed` durumunun nedeni (tanılama için).
pub fn reason() -> String {
    REASON.lock().map(|r| r.clone()).unwrap_or_default()
}

fn fail(why: String) {
    if let Ok(mut reason) = REASON.lock() {
        *reason = why;
    }
    set(State::Failed);
}

/// Plasma'nın, `window` penceresinin (`rect`: yeri) durduğu ekranlardaki masaüstünü saydamlaştırır.
/// İş ayrı bir iş parçacığında yürür (kabuğun yanıtı beklenirken akvaryum çizmeyi sürdürür);
/// sonucu `state` bildirir.
pub fn start(window: u32, rect: Rect) {
    let Ok(mut job) = JOB.lock() else { return };
    if job.as_ref().is_some_and(|j| j.window == window) {
        return;
    }
    if let Some(mut old) = job.take() {
        old.cancel.store(true, Ordering::Relaxed);
        if let Some(thread) = old.thread.take() {
            let _ = thread.join();
        }
    }
    let Some(generation) = session() else { return fail(tr("bu masaüstü Plasma 5 değil", "this desktop is not Plasma 5").to_string()) };
    let body = match install(generation) {
        Ok(body) => body,
        Err(e) => return fail(e),
    };
    set(State::Trying);
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    let thread = std::thread::Builder::new().name("plasma".into()).spawn(move || {
        let result = host(rect, &body, &flag);
        // Vazgeçildiyse eski duvar kâğıdını `stop` geri koyar.
        if flag.load(Ordering::Relaxed) {
            return;
        }
        match result {
            Ok(()) => set(State::Clear),
            Err(e) => {
                // Kilit alınamadıysa duvar kâğıdı başka bir akvaryumundur: ona dokunulmaz.
                if holds_lock() {
                    restore();
                    release_lock();
                }
                fail(e);
            }
        }
    });
    match thread {
        Ok(thread) => *job = Some(Job { window, rect, cancel, thread: Some(thread) }),
        Err(e) => fail(e.to_string()),
    }
}

/// Duvar kâğıdı modundan çıkılırken: Plasma eski duvar kâğıdına döner. Akvaryumun penceresi bu
/// sırada hâlâ masaüstünün altındadır ve duvar kâğıdı çizilene dek orada kalır: arada siyah bir
/// ekran görünmez.
pub fn stop() {
    let job = JOB.lock().ok().and_then(|mut job| job.take());
    if let Some(mut job) = job {
        job.cancel.store(true, Ordering::Relaxed);
        if let Some(thread) = job.thread.take() {
            let _ = thread.join();
        }
        // Deneme başarısız bittiyse eski duvar kâğıdı zaten geri konmuş, kilit bırakılmıştır.
        if holds_lock() {
            if restore() {
                let until = Instant::now() + RETURN_WAIT;
                while Instant::now() < until && x11::plasma_clear_share(job.rect).is_some_and(|share| share > SOLID_ENOUGH) {
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
            x11::see_through(None);
            release_lock();
        }
    }
    set(State::Idle);
}

/// Açılışta: akvaryum önceki çalışmasında Plasma'yı eski duvar kâğıdına döndüremeden kapandıysa
/// şimdi döndürür. Duvar kâğıdı olarak çalışan başka bir akvaryum varsa (kilit onda) dokunmaz.
pub fn recover() {
    if marker().is_some_and(|m| m.exists()) && session().is_some() && lock_path().is_some_and(|path| try_lock(&path).is_ok_and(|lock| lock.is_some())) && restore() {
        x11::see_through(None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_plasma_5_desktop_can_show_the_aquarium_as_its_wallpaper() {
        assert_eq!(generation("KDE", "5"), Some(Generation::Five));
        assert_eq!(generation("ubuntu:KDE", " 5 "), Some(Generation::Five));
        assert_eq!(generation("kde", "5"), Some(Generation::Five));
        // Plasma 6, sürümü bilinmeyen oturum ve başka masaüstleri.
        assert_eq!(generation("KDE", "6"), None);
        assert_eq!(generation("KDE", ""), None);
        assert_eq!(generation("GNOME", "5"), None);
        assert_eq!(generation("XFCE:KDE-like", "5"), None);
        assert_eq!(generation("", ""), None);
    }

    const LOCK: &str = "/run/user/1000/pc-aquarium-wallpaper.lock";

    #[test]
    fn the_scripts_fit_on_one_line_inside_single_quotes() {
        for script in [host_script((1920, -120, 2560, 1440), "tank-0123456789abcdef.qml", LOCK, 99), restore_script(None), restore_script(Some("@TOKEN@"))] {
            assert!(!script.contains('\'') && !script.contains('\n') && !script.contains('\\'), "{script}");
            assert!(script.starts_with(&format!("var id = \"{PLUGIN}\"; var ds = desktops(); ")), "{script}");
            assert!(script.ends_with(';'), "{script}");
            // Ayraçlar dengeli.
            for (open, close) in [('{', '}'), ('(', ')'), ('[', ']')] {
                assert_eq!(script.matches(open).count(), script.matches(close).count(), "{open}{close} {script}");
            }
            assert_eq!(script.matches('"').count() % 2, 0, "{script}");
        }
    }

    #[test]
    fn the_host_script_carries_the_place_and_the_lock() {
        let script = host_script((1920, -120, 2560, 1440), "tank-0123456789abcdef.qml", LOCK, 1234567);
        // Pencerenin sağ ve alt kenarı ekranlarla karşılaştırılır.
        assert!(script.contains("g.x < 4480 && g.x + g.width > 1920 && g.y < 1320 && g.y + g.height > -120"), "{script}");
        // Eski tür yalnızca masaüstü henüz eklentiye çevrilmemişken not edilir; isteğin numarası,
        // eklenti onu görünce öteki ayarlar yerinde olsun diye en son yazılır.
        assert!(script.contains("if (!ours) { d.writeConfig(\"Previous\", d.wallpaperPlugin); }"));
        assert!(script.contains("d.writeConfig(\"Body\", \"tank-0123456789abcdef.qml\"); d.writeConfig(\"Lock\", \"/run/user/1000/pc-aquarium-wallpaper.lock\"); d.writeConfig(\"Token\", 1234567); d.wallpaperPlugin = id;"), "{script}");
        assert!(script.ends_with("print(\"pcaq hosted \" + n);"));
        // Alışılmadık bir klasör adı betiği bozmaz.
        assert!(host_script((0, 0, 1, 1), "x", "/a\"b\\c", 1).contains("d.writeConfig(\"Lock\", \"/a\\\"b\\\\c\");"));
    }

    #[test]
    fn the_plugin_gives_up_only_its_own_request() {
        assert!(!restore_script(None).contains("Token"));
        let script = restore_script(Some("77"));
        // Ayar grubu seçildikten sonra, eski tür geri konmadan önce bakılır.
        assert!(script.contains("\"General\"]; if (d.readConfig(\"Token\", 0) != 77) { continue; } var p = "), "{script}");
    }

    #[test]
    fn replies_are_told_apart_from_error_messages() {
        assert_eq!(count("pcaq hosted 2", "hosted"), Ok(2));
        assert_eq!(count(" pcaq restored 0\n", "restored"), Ok(0));
        // Başka bir betiğin yanıtı, yarım yanıt ve betik motorunun hata iletisi.
        assert!(count("pcaq restored 1", "hosted").is_err());
        assert!(count("pcaq hosted", "hosted").is_err());
        assert_eq!(count("Error: desktops is not defined at line 1", "hosted"), Err("Error: desktops is not defined at line 1".to_string()));
        assert!(count("", "hosted").is_err());
        let long = "x".repeat(500);
        assert!(count(&long, "hosted").unwrap_err().chars().count() <= 161);
    }

    #[test]
    fn the_lock_tells_whether_an_aquarium_is_running() {
        let folder = std::env::temp_dir().join(format!("pc-aquarium-lock-test-{}", std::process::id()));
        let path = folder.join("sub").join(LOCK_FILE);
        // Klasör yoksa açılır; ilk gelen kilidi alır, ikincisi alamaz.
        let first = try_lock(&path).unwrap();
        assert!(first.is_some());
        assert!(try_lock(&path).unwrap().is_none());
        // Eklentinin yoklaması da (paylaşımlı kilit) akvaryum çalışırken geri çevrilir.
        let probe = File::open(&path).unwrap();
        assert_ne!(unsafe { libc::flock(probe.as_raw_fd(), libc::LOCK_SH | libc::LOCK_NB) }, 0);
        // Dosya kapanınca kilit açılır; süreç öldürüldüğünde de böyle olur.
        drop(first);
        assert_eq!(unsafe { libc::flock(probe.as_raw_fd(), libc::LOCK_SH | libc::LOCK_NB) }, 0);
        drop(probe);
        assert!(try_lock(&path).unwrap().is_some());
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn the_waiting_plugin_is_seen_in_the_list_of_locks() {
        let locks = "1: FLOCK  ADVISORY  WRITE 11893 08:30:246990 0 EOF\n1: -> FLOCK  ADVISORY  READ 11923 08:30:246990 0 EOF\n2: POSIX  ADVISORY  WRITE 700 00:1a:246991 0 EOF\n3: FLOCK  ADVISORY  WRITE 701 08:30:46990 0 EOF\n";
        assert!(waits_on(locks, 246990));
        // Kilidi yalnızca tutan var, dosya listede yok, ya da numarası bizimkiyle bitiyor.
        assert!(!waits_on(locks, 246991));
        assert!(!waits_on(locks, 46990));
        assert!(!waits_on(locks, 5));
        assert!(!waits_on("", 246990));
        // Daha derindeki bekleyenler girintilidir; başka türden kilitler sayılmaz.
        assert!(waits_on("7:   -> FLOCK  ADVISORY  READ 12 00:2d:57 0 EOF\n", 57));
        assert!(!waits_on("7: -> POSIX  ADVISORY  READ 12 00:2d:57 0 EOF\n", 57));
    }

    #[test]
    fn the_plugin_files_agree_with_each_other() {
        let files = files(Generation::Five);
        let text = |place: &str| files.iter().find(|f| f.0 == place).map(|f| f.1.as_str()).unwrap_or_else(|| panic!("{place} yok"));
        // Kimlik, klasörün adıyla aynı olmalı.
        assert!(text("metadata.json").contains(&format!("\"Id\": \"{PLUGIN}\"")));
        // Betiklerin yazdığı ve eklentinin okuduğu her ayar tanımlı.
        let settings = text("contents/config/main.xml");
        let (place, tank) = files.last().unwrap();
        for key in ["Body", "Lock", "Token", "Previous"] {
            assert!(settings.contains(&format!("<entry name=\"{key}\"")), "{key}");
            assert!(host_script((0, 0, 1, 1), "x", LOCK, 1).contains(&format!("\"{key}\"")), "{key}");
        }
        assert_eq!(settings.matches("<entry ").count(), 4);
        for key in ["Lock", "Token"] {
            assert!(tank.contains(&format!("cfg.{key}")), "{key}");
        }
        // Asıl işi yapan dosyanın adı içeriğinden gelir ve `main.qml`'in kabul ettiği kalıptadır.
        let name = place.strip_prefix("contents/ui/").unwrap();
        assert_eq!(name, format!("tank-{:016x}.qml", digest(tank)));
        assert!(name.len() == 25 && name[5..21].bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
        assert!(text("contents/ui/main.qml").contains("/^tank-[0-9a-f]+\\.qml$/.test(wallpaper.configuration.Body)"));
        // Geri dönme komutu yerine yazılmış ve QML dizesini bozmuyor.
        assert!(!tank.contains("@GO_BACK@"));
        let line = tank.lines().find(|l| l.contains("dbus-send")).unwrap().trim();
        let (before, after) = ("shell.connectSource(\"", "\".replace(/@TOKEN@/g, tank.token));");
        assert!(line.starts_with(before) && line.ends_with(after), "{line}");
        let inner = &line[before.len()..line.len() - after.len()];
        assert!(!inner.replace("\\\"", "").contains('"'), "{inner}");
        assert_eq!(inner.replace("\\\"", "\""), go_back_command());
        assert_eq!(go_back_command().matches(&restore_script(Some("@TOKEN@"))).count(), 2);
        // Satır sonları dosyanın geldiği sisteme bağlı kalmaz.
        assert!(files.iter().all(|f| !f.1.contains('\r')));
    }

    #[test]
    fn every_request_gets_a_number_of_its_own() {
        let tokens: Vec<u32> = (0..64).map(|_| fresh_token()).collect();
        assert!(tokens.iter().all(|t| (1..=0x7FFF_FFFF).contains(t)));
        let mut unique = tokens.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), tokens.len());
    }

    #[test]
    fn the_digest_is_fnv_1a() {
        assert_eq!(digest(""), 0xcbf29ce484222325);
        assert_eq!(digest("a"), 0xaf63dc4c8601ec8c);
        assert_eq!(digest("foobar"), 0x85944171f73967e8);
    }
}
