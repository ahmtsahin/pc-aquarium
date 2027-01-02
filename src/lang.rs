//! Diller: arayüzün hangi dilde yazılacağı ve çevrilmiş metinler.
//!
//! Dil ya elle seçilir (simge menüsü, `G` tuşu, `--lang`) ya da Windows'un görüntüleme dilinden
//! alınır: Windows desteklenen dillerden birindeyse o dil, değilse İngilizce.
//!
//! Arayüz metinlerinin hepsi buradaki tablodadır: her satır bir metin, her sütun bir dil. Yeni
//! bir dil eklemek, `Lang`'a bir değer ve tablolara bir sütun eklemek demektir; sınamalar eksik
//! ya da yer tutucusu uyuşmayan çeviriyi yakalar. Tanılama çıktıları ve hata iletileri
//! (`note!`, `tell!`, `text2!`) bu tabloda değildir: Türkçede Türkçe, öteki dillerde İngilizcedir.

use std::sync::atomic::{AtomicU8, Ordering};

/// Sıra, tablolardaki sütun sırasıdır.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Lang {
    En,
    Tr,
    De,
    Fr,
    Es,
    It,
    Pt,
    Ru,
}

pub const COUNT: usize = 8;
pub const ALL: [Lang; COUNT] = [Lang::En, Lang::Tr, Lang::De, Lang::Fr, Lang::Es, Lang::It, Lang::Pt, Lang::Ru];

impl Lang {
    pub fn index(self) -> usize {
        self as usize
    }

    /// Ayar dosyasında ve `--lang` seçeneğinde kullanılan iki harfli kod.
    pub fn code(self) -> &'static str {
        ["en", "tr", "de", "fr", "es", "it", "pt", "ru"][self.index()]
    }

    pub fn from_code(code: &str) -> Option<Lang> {
        let code = code.trim().to_lowercase();
        ALL.into_iter().find(|l| l.code() == code)
    }

    /// Parses a language code from a BCP-47 or POSIX locale tag (e.g. "tr-TR", "en_US.UTF-8").
    #[cfg(any(not(windows), test))]
    pub fn from_locale(tag: &str) -> Option<Lang> {
        let primary = tag.trim().split(['-', '_', '.', '@']).next()?;
        Self::from_code(primary)
    }

    /// Dilin kendi dilindeki adı: menüde hangi dil seçili olursa olsun tanınır.
    pub fn native_name(self) -> &'static str {
        ["English", "Türkçe", "Deutsch", "Français", "Español", "Italiano", "Português", "Русский"][self.index()]
    }

    /// Windows'un dil numarasının birincil kısmından (alt 10 bit) dil; desteklenmiyorsa `None`.
    #[cfg(any(windows, test))]
    pub fn from_windows(primary: u16) -> Option<Lang> {
        match primary & 0x3ff {
            0x09 => Some(Lang::En),
            0x1f => Some(Lang::Tr),
            0x07 => Some(Lang::De),
            0x0c => Some(Lang::Fr),
            0x0a => Some(Lang::Es),
            0x10 => Some(Lang::It),
            0x16 => Some(Lang::Pt),
            0x19 => Some(Lang::Ru),
            _ => None,
        }
    }

    /// Sıradaki dil (`G` tuşu).
    pub fn next(self) -> Lang {
        ALL[(self.index() + 1) % COUNT]
    }

    /// Ondalık ayırıcı virgül mü? İngilizce dışındaki dillerin hepsinde öyle.
    fn decimal_comma(self) -> bool {
        self != Lang::En
    }
}

/// Elle seçilen dil: 0 = seçilmedi (Windows'un dili geçerli), öteki değerler dil sırası + 1.
static CHOICE: AtomicU8 = AtomicU8::new(0);

/// Dili seçer; `None` Windows'un görüntüleme diline döner. Uygulamanın her yeri dili buradan
/// okuduğu için seçim çalışırken de değiştirilebilir.
pub fn set(choice: Option<Lang>) {
    CHOICE.store(choice.map(|l| l.index() as u8 + 1).unwrap_or(0), Ordering::Relaxed);
}

/// Elle seçilmiş dil; `None` ise Windows'un dili izleniyor.
pub fn choice() -> Option<Lang> {
    match CHOICE.load(Ordering::Relaxed) {
        0 => None,
        n => ALL.get(n as usize - 1).copied(),
    }
}

/// Windows'un görüntüleme dili; desteklenmeyen bir dilse İngilizce.
#[cfg(windows)]
pub fn system() -> Lang {
    Lang::from_windows(unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() }).unwrap_or(Lang::En)
}

#[cfg(target_os = "macos")]
pub fn system() -> Lang {
    let mut buf = [0u8; 32];
    unsafe { crate::sys::macos_ffi::pa_system_lang(buf.as_mut_ptr() as *mut std::ffi::c_char, buf.len() as i32) };
    let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    let tag = std::str::from_utf8(&buf[..len]).unwrap_or("");
    Lang::from_locale(tag)
        .or_else(|| std::env::var("LC_ALL").ok().and_then(|v| Lang::from_locale(&v)))
        .or_else(|| std::env::var("LANG").ok().and_then(|v| Lang::from_locale(&v)))
        .unwrap_or(Lang::En)
}

/// Linux: ortam değişkenlerinden, çeviri kitaplıklarının (gettext) baktığı sırayla. `LANGUAGE` bir
/// öncelik listesidir ("tr:en"): desteklenen ilk dil alınır. Ötekilerde tanımlı olan ilk değişken
/// geçerlidir; desteklenmeyen bir dilse İngilizce.
#[cfg(not(any(windows, target_os = "macos")))]
pub fn system() -> Lang {
    let var = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    system_from(var("LANGUAGE").as_deref(), ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter().find_map(var).as_deref())
}

#[cfg(any(not(any(windows, target_os = "macos")), test))]
fn system_from(language: Option<&str>, locale: Option<&str>) -> Lang {
    language.and_then(|list| list.split(':').find_map(Lang::from_locale)).or_else(|| locale.and_then(Lang::from_locale)).unwrap_or(Lang::En)
}

/// Geçerli dil: elle seçilen, yoksa Windows'unki.
pub fn current() -> Lang {
    choice().unwrap_or_else(system)
}

/// Seçim kodu (simge menüsüyle paylaşılır): 0 Windows'un dili, öteki değerler dil sırası + 1.
pub fn choice_code() -> u8 {
    CHOICE.load(Ordering::Relaxed)
}

pub fn choice_from_code(code: u8) -> Option<Lang> {
    match code {
        0 => None,
        n => ALL.get(n as usize - 1).copied(),
    }
}

/// Metindeki `{}` yer tutucularını sırayla doldurur. Biçim, derleme zamanında bilinmeyen
/// (çeviri tablosundan gelen) metinler içindir.
pub fn fill(template: &str, args: &[&str]) -> String {
    let mut out = String::with_capacity(template.len() + 24);
    let mut rest = template;
    let mut next = 0;
    while let Some(at) = rest.find("{}") {
        out.push_str(&rest[..at]);
        out.push_str(args.get(next).copied().unwrap_or(""));
        next += 1;
        rest = &rest[at + 2..];
    }
    out.push_str(rest);
    out
}

/// Sayı: İngilizcede ondalık nokta, öteki dillerde virgül.
pub fn number(lang: Lang, x: f32, decimals: usize) -> String {
    let s = format!("{:.*}", decimals, x);
    if lang.decimal_comma() {
        s.replace('.', ",")
    } else {
        s
    }
}

/// Yüzde: Türkçede işaret başta (%33), öteki dillerde sonda (33%).
pub fn percent(lang: Lang, x: f32) -> String {
    let n = number(lang, x, if x < 10.0 { 1 } else { 0 });
    if lang == Lang::Tr {
        format!("%{n}")
    } else {
        format!("{n}%")
    }
}

macro_rules! texts {
    ($($key:ident: $en:literal, $tr:literal, $de:literal, $fr:literal, $es:literal, $it:literal, $pt:literal, $ru:literal;)*) => {
        /// Arayüzde görünen metinler.
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum Msg { $($key),* }

        /// Sütunlar: İngilizce, Türkçe, Almanca, Fransızca, İspanyolca, İtalyanca, Portekizce, Rusça.
        const TABLE: &[[&str; COUNT]] = &[$([$en, $tr, $de, $fr, $es, $it, $pt, $ru]),*];

        #[cfg(test)]
        const KEYS: &[&str] = &[$(stringify!($key)),*];
    };
}

texts! {
    // --- panel
    Aquarium: "AQUARIUM", "AKVARYUM", "AQUARIUM", "AQUARIUM", "ACUARIO", "ACQUARIO", "AQUÁRIO", "АКВАРИУМ";
    Demo: "DEMO", "DEMO", "DEMO", "DÉMO", "DEMO", "DEMO", "DEMO", "ДЕМО";
    Cpu: "CPU", "İşlemci", "CPU", "Processeur", "CPU", "CPU", "CPU", "ЦП";
    Network: "Network", "Ağ", "Netzwerk", "Réseau", "Red", "Rete", "Rede", "Сеть";
    Vram: "VRAM", "VRAM", "VRAM", "VRAM", "VRAM", "VRAM", "VRAM", "Видеопамять";
    GpuMemory: "GPU memory", "GPU belleği", "GPU-Speicher", "Mémoire GPU", "Memoria GPU", "Memoria GPU", "Memória da GPU", "Память GPU";
    Jelly: "GPU jellyfish", "GPU denizanası", "GPU-Qualle", "Méduse GPU", "Medusa GPU", "Medusa GPU", "Água-viva GPU", "Медуза GPU";
    GpuHint: "Pulse · GPU load    Pink fill · memory", "Nabız · GPU yükü    Pembe dolgu · bellek", "Puls · GPU-Last    Rosa Füllung · Speicher", "Pulsation · charge GPU    Niveau rose · mémoire", "Pulso · carga de GPU    Nivel rosa · memoria", "Pulsazioni · carico GPU    Livello rosa · memoria", "Pulso · uso da GPU    Nível rosa · memória", "Пульс — нагрузка, розовый цвет — память";
    Memory: "Memory", "Bellek", "Arbeitsspeicher", "Mémoire", "Memoria", "Memoria", "Memória", "Память";
    Connections: "Connections", "Bağlantı", "Verbindungen", "Connexions", "Conexiones", "Connessioni", "Conexões", "Соединения";
    NoConnections: "none", "yok", "keine", "aucune", "ninguna", "nessuna", "nenhuma", "нет";
    StatsLine: "{} processes  ·  {} fish  ·  {} connections", "{} süreç  ·  {} balık  ·  {} bağlantı", "{} Prozesse  ·  {} Fische  ·  {} Verbindungen", "{} processus  ·  {} poissons  ·  {} connexions", "{} procesos  ·  {} peces  ·  {} conexiones", "{} processi  ·  {} pesci  ·  {} connessioni", "{} processos  ·  {} peixes  ·  {} conexões", "Процессы: {}  ·  Рыбы: {}  ·  Соединения: {}";
    UnitGb: "GB", "GB", "GB", "Go", "GB", "GB", "GB", "ГБ";
    UnitMb: "MB", "MB", "MB", "Mo", "MB", "MB", "MB", "МБ";
    UnitKb: "KB", "KB", "KB", "ko", "KB", "KB", "KB", "КБ";
    UnitB: "B", "B", "B", "o", "B", "B", "B", "Б";
    PerSec: "/s", "/sn", "/s", "/s", "/s", "/s", "/s", "/с";

    // --- bilgi kartları
    ProcessCount: "{} processes", "{} süreç", "{} Prozesse", "{} processus", "{} procesos", "{} processi", "{} processos", "процессов: {}";
    ConnectionCount: "{} connections", "{} bağlantı", "{} Verbindungen", "{} connexions", "{} conexiones", "{} connessioni", "{} conexões", "соединений: {}";
    LabelledHint: "These fish are labelled in the tank", "Bu balıkların adları akvaryumda yazıyor", "Diese Fische sind im Aquarium beschriftet", "Ces poissons sont étiquetés dans l'aquarium", "Estos peces están etiquetados en el acuario", "Questi pesci sono etichettati nell'acquario", "Estes peixes estão identificados no aquário", "Эти рыбы подписаны в аквариуме";
    MorePrograms: "+{} more programs", "+{} program daha", "+{} weitere Programme", "+{} autres programmes", "+{} programas más", "+{} altri programmi", "+{} outros programas", "Ещё программ: {}";
    OtherCountries: "Other countries", "Öteki ülkeler", "Weitere Länder", "Autres pays", "Otros países", "Altri paesi", "Outros países", "Другие страны";
    MoreCountries: "+{} more countries", "+{} ülke daha", "+{} weitere Länder", "+{} autres pays", "+{} países más", "+{} altri paesi", "+{} outros países", "Ещё стран: {}";
    UnknownCountry: "Unknown", "Bilinmiyor", "Unbekannt", "Inconnu", "Desconocido", "Sconosciuto", "Desconhecido", "Неизвестно";

    // --- bildirimler
    LabelsBig: "Labels: big fish", "Etiketler: büyük balıklar", "Namen: große Fische", "Noms : gros poissons", "Nombres: peces grandes", "Nomi: pesci grandi", "Nomes: peixes grandes", "Подписи: крупные рыбы";
    LabelsAll: "Labels: all", "Etiketler: hepsi", "Namen: alle", "Noms : tous", "Nombres: todos", "Nomi: tutti", "Nomes: todos", "Подписи: все";
    LabelsOff: "Labels: off", "Etiketler: kapalı", "Namen: aus", "Noms : masqués", "Nombres: ocultos", "Nomi: nascosti", "Nomes: ocultos", "Подписи: выкл.";
    PanelOn: "Panel: on", "Panel: açık", "Panel: an", "Panneau : affiché", "Panel: visible", "Pannello: visibile", "Painel: visível", "Панель: вкл.";
    PanelOff: "Panel: off", "Panel: kapalı", "Panel: aus", "Panneau : masqué", "Panel: oculto", "Pannello: nascosto", "Painel: oculto", "Панель: выкл.";
    TimeMorning: "Morning", "Sabah", "Morgen", "Matin", "Mañana", "Mattina", "Manhã", "Утро";
    TimeNoon: "Noon", "Öğle", "Mittag", "Midi", "Mediodía", "Mezzogiorno", "Meio-dia", "Полдень";
    TimeSunset: "Sunset", "Gün batımı", "Sonnenuntergang", "Coucher du soleil", "Atardecer", "Tramonto", "Pôr do sol", "Закат";
    TimeNight: "Night", "Gece", "Nacht", "Nuit", "Noche", "Notte", "Noite", "Ночь";
    TimeSystemClock: "Time: system clock", "Saat: bilgisayarın saati", "Zeit: Systemuhr", "Heure : horloge du système", "Hora: reloj del sistema", "Ora: orologio di sistema", "Hora: relógio do sistema", "Время: системные часы";
    SceneIs: "Scenery: {}", "Manzara: {}", "Kulisse: {}", "Décor : {}", "Escenario: {}", "Scenario: {}", "Cenário: {}", "Декорации: {}";
    DemoData: "Demo data", "Demo verisi", "Demodaten", "Données de démonstration", "Datos de demostración", "Dati dimostrativi", "Dados de demonstração", "Демо-данные";
    RealProcesses: "Real processes", "Gerçek süreçler", "Echte Prozesse", "Processus réels", "Procesos reales", "Processi reali", "Processos reais", "Настоящие процессы";
    LanguageIs: "Language: {}", "Dil: {}", "Sprache: {}", "Langue : {}", "Idioma: {}", "Lingua: {}", "Idioma: {}", "Язык: {}";
    LanguageFollowsWindows: "Language: follows Windows ({})", "Dil: Windows'un dili ({})", "Sprache: wie Windows ({})", "Langue : celle de Windows ({})", "Idioma: el de Windows ({})", "Lingua: quella di Windows ({})", "Idioma: o do Windows ({})", "Язык: как в Windows ({})";
    JoinedTank: "{} joined the tank", "{} akvaryuma girdi", "{} ist jetzt im Aquarium", "{} rejoint l'aquarium", "{} entra en el acuario", "{} entra nell'acquario", "{} entra no aquário", "{} теперь в аквариуме";
    SwamAway: "{} swam away", "{} yüzüp gitti", "{} schwimmt davon", "{} quitte l'aquarium", "{} se va nadando", "{} lascia l'acquario", "{} vai embora nadando", "{} уплывает";
    BecameWhale: "{} grew into a whale", "{} balinaya dönüştü", "{} ist zum Wal geworden", "{} est devenu une baleine", "{} se ha convertido en ballena", "{} è diventato una balena", "{} virou uma baleia", "{} теперь кит";
    OneScreenOnly: "Only one screen is connected", "Tek ekran bağlı", "Nur ein Bildschirm angeschlossen", "Un seul écran est connecté", "Solo hay una pantalla conectada", "È collegato un solo schermo", "Só há uma tela conectada", "Подключён только один экран";
    ScreenIs: "Screen: {}", "Ekran: {}", "Bildschirm: {}", "Écran : {}", "Pantalla: {}", "Schermo: {}", "Tela: {}", "Экран: {}";
    ScreenIsLater: "Screen: {} (in wallpaper mode)", "Ekran: {} (duvar kâğıdı modunda)", "Bildschirm: {} (im Hintergrundbild-Modus)", "Écran : {} (en mode fond d'écran)", "Pantalla: {} (en modo fondo de pantalla)", "Schermo: {} (in modalità sfondo)", "Tela: {} (no modo papel de parede)", "Экран: {} (в режиме обоев)";
    AutostartOn: "Will start as wallpaper with Windows", "Windows açılınca duvar kâğıdı olarak başlayacak", "Startet künftig mit Windows als Hintergrundbild", "Démarrera avec Windows comme fond d'écran", "Se iniciará con Windows como fondo de pantalla", "Si avvierà con Windows come sfondo", "Vai iniciar com o Windows como papel de parede", "Будет запускаться с Windows как обои";
    AutostartOff: "Autostart turned off", "Açılışta başlatma kapatıldı", "Autostart ausgeschaltet", "Démarrage automatique désactivé", "Inicio automático desactivado", "Avvio automatico disattivato", "Início automático desativado", "Автозапуск отключён";
    Saved: "Saved: {}", "Kaydedildi: {}", "Gespeichert: {}", "Enregistré : {}", "Guardado: {}", "Salvato: {}", "Salvo: {}", "Сохранено: {}";
    NotSaved: "Could not save: {}", "Kaydedilemedi: {}", "Speichern fehlgeschlagen: {}", "Échec de l'enregistrement : {}", "No se pudo guardar: {}", "Impossibile salvare: {}", "Não foi possível salvar: {}", "Не удалось сохранить: {}";

    // --- yardım satırı
    HelpWallpaper: "Click the desktop: feed   ·   Middle click: startle   ·   Hover a fish: details   ·   Drag the panel: move it   ·   Settings and exit: the fish icon in the notification area", "Masaüstüne tıkla: yem at   ·   Orta tık: ürküt   ·   Balığın üstüne gel: bilgi   ·   Paneli sürükle: taşı   ·   Ayarlar ve çıkış: bildirim alanındaki balık simgesi", "Desktop anklicken: füttern   ·   Mittelklick: aufscheuchen   ·   Maus auf einen Fisch: Details   ·   Panel ziehen: verschieben   ·   Einstellungen und Beenden: Fischsymbol im Infobereich", "Cliquez sur le bureau : nourrir   ·   Clic du milieu : effrayer   ·   Survolez un poisson : détails   ·   Glissez le panneau : déplacer   ·   Réglages et sortie : l'icône poisson dans la zone de notification", "Clic en el escritorio: dar de comer   ·   Clic central: asustar   ·   Pasa sobre un pez: detalles   ·   Arrastra el panel: mover   ·   Ajustes y salir: el icono del pez en el área de notificación", "Clic sul desktop: dai da mangiare   ·   Clic centrale: spaventa   ·   Passa su un pesce: dettagli   ·   Trascina il pannello: sposta   ·   Impostazioni e uscita: l'icona del pesce nell'area di notifica", "Clique na área de trabalho: alimentar   ·   Clique do meio: assustar   ·   Passe sobre um peixe: detalhes   ·   Arraste o painel: mover   ·   Configurações e sair: o ícone do peixe na área de notificação", "Щелчок по рабочему столу: покормить   ·   Средний щелчок: спугнуть   ·   Наведите на рыбу: сведения   ·   Перетащите панель: переместить   ·   Настройки и выход: значок рыбы в области уведомлений";
    HelpWallpaperKeys: "Click the desktop: feed   ·   Middle click: startle   ·   Hover a fish: details   ·   Drag the panel: move it   ·   Then on the keyboard: W window, Q quit", "Masaüstüne tıkla: yem at   ·   Orta tık: ürküt   ·   Balığın üstüne gel: bilgi   ·   Paneli sürükle: taşı   ·   Sonra klavyeden: W pencere, Q çıkış", "Desktop anklicken: füttern   ·   Mittelklick: aufscheuchen   ·   Maus auf einen Fisch: Details   ·   Panel ziehen: verschieben   ·   Danach per Tastatur: W Fenster, Q Beenden", "Cliquez sur le bureau : nourrir   ·   Clic du milieu : effrayer   ·   Survolez un poisson : détails   ·   Glissez le panneau : déplacer   ·   Puis au clavier : W fenêtre, Q quitter", "Clic en el escritorio: dar de comer   ·   Clic central: asustar   ·   Pasa sobre un pez: detalles   ·   Arrastra el panel: mover   ·   Después, con el teclado: W ventana, Q salir", "Clic sul desktop: dai da mangiare   ·   Clic centrale: spaventa   ·   Passa su un pesce: dettagli   ·   Trascina il pannello: sposta   ·   Poi dalla tastiera: W finestra, Q esci", "Clique na área de trabalho: alimentar   ·   Clique do meio: assustar   ·   Passe sobre um peixe: detalhes   ·   Arraste o painel: mover   ·   Depois, no teclado: W janela, Q sair", "Щелчок по рабочему столу: покормить   ·   Средний щелчок: спугнуть   ·   Наведите на рыбу: сведения   ·   Перетащите панель: переместить   ·   Затем с клавиатуры: W — окно, Q — выход";
    HelpWindow: "Click: feed  ·  Right click: startle  ·  L: labels  ·  H: panel (drag to move)  ·  T: time of day  ·  D: demo  ·  W: wallpaper  ·  F11: fullscreen  ·  M: screen  ·  S: save image  ·  G: language  ·  Esc: quit", "Tıkla: yem at  ·  Sağ tık: ürküt  ·  L: etiketler  ·  H: panel (sürükle: taşı)  ·  T: gün/gece  ·  D: demo  ·  W: duvar kâğıdı  ·  F11: tam ekran  ·  M: ekran  ·  S: görüntü kaydet  ·  G: dil  ·  Esc: çık", "Klick: füttern  ·  Rechtsklick: aufscheuchen  ·  L: Namen  ·  H: Panel (ziehen: verschieben)  ·  T: Tageszeit  ·  D: Demo  ·  W: Hintergrundbild  ·  F11: Vollbild  ·  M: Bildschirm  ·  S: Bild speichern  ·  G: Sprache  ·  Esc: Beenden", "Clic : nourrir  ·  Clic droit : effrayer  ·  L : noms  ·  H : panneau (glisser : déplacer)  ·  T : moment de la journée  ·  D : démo  ·  W : fond d'écran  ·  F11 : plein écran  ·  M : écran  ·  S : enregistrer l'image  ·  G : langue  ·  Échap : quitter", "Clic: dar de comer  ·  Clic derecho: asustar  ·  L: nombres  ·  H: panel (arrastrar: mover)  ·  T: hora del día  ·  D: demo  ·  W: fondo de pantalla  ·  F11: pantalla completa  ·  M: pantalla  ·  S: guardar imagen  ·  G: idioma  ·  Esc: salir", "Clic: dai da mangiare  ·  Clic destro: spaventa  ·  L: nomi  ·  H: pannello (trascina: sposta)  ·  T: ora del giorno  ·  D: demo  ·  W: sfondo  ·  F11: schermo intero  ·  M: schermo  ·  S: salva immagine  ·  G: lingua  ·  Esc: esci", "Clique: alimentar  ·  Clique direito: assustar  ·  L: nomes  ·  H: painel (arraste: mover)  ·  T: hora do dia  ·  D: demo  ·  W: papel de parede  ·  F11: tela cheia  ·  M: tela  ·  S: salvar imagem  ·  G: idioma  ·  Esc: sair", "Щелчок: покормить  ·  Правый щелчок: спугнуть  ·  L: подписи  ·  H: панель (перетащить: переместить)  ·  T: время суток  ·  D: демо  ·  W: обои  ·  F11: полный экран  ·  M: экран  ·  S: сохранить снимок  ·  G: язык  ·  Esc: выход";

    // --- simge menüsü
    MenuWallpaper: "Wallpaper mode", "Duvar kâğıdı modu", "Hintergrundbild-Modus", "Mode fond d'écran", "Modo fondo de pantalla", "Modalità sfondo", "Modo papel de parede", "Режим обоев";
    MenuFullscreen: "Fullscreen window", "Tam ekran pencere", "Vollbildfenster", "Fenêtre plein écran", "Ventana a pantalla completa", "Finestra a schermo intero", "Janela em tela cheia", "Полноэкранное окно";
    MenuScreen: "Screen", "Ekran", "Bildschirm", "Écran", "Pantalla", "Schermo", "Tela", "Экран";
    MenuAllScreens: "All screens (one wide aquarium)", "Bütün ekranlar (tek geniş akvaryum)", "Alle Bildschirme (ein breites Aquarium)", "Tous les écrans (un seul grand aquarium)", "Todas las pantallas (un solo acuario ancho)", "Tutti gli schermi (un unico acquario largo)", "Todas as telas (um único aquário largo)", "Все экраны (один широкий аквариум)";
    MenuPanel: "Info panel", "Bilgi paneli", "Infopanel", "Panneau d'informations", "Panel de información", "Pannello informativo", "Painel de informações", "Информационная панель";
    MenuLabels: "Labels: big / all / off", "Etiketler: büyükler / hepsi / kapalı", "Namen: große / alle / aus", "Noms : gros / tous / masqués", "Nombres: grandes / todos / ocultos", "Nomi: grandi / tutti / nascosti", "Nomes: grandes / todos / ocultos", "Подписи: крупные / все / выкл.";
    MenuTime: "Time of day: auto / morning / noon / sunset / night", "Günün saati: otomatik / sabah / öğle / akşam / gece", "Tageszeit: automatisch / Morgen / Mittag / Abend / Nacht", "Moment de la journée : auto / matin / midi / soir / nuit", "Hora del día: auto / mañana / mediodía / atardecer / noche", "Ora del giorno: auto / mattina / mezzogiorno / tramonto / notte", "Hora do dia: auto / manhã / meio-dia / pôr do sol / noite", "Время суток: авто / утро / полдень / закат / ночь";
    MenuScene: "Scenery", "Manzara", "Kulisse", "Décor", "Escenario", "Scenario", "Cenário", "Декорации";
    MenuDemo: "Demo data (hide your own programs)", "Demo verisi (kendi programlarını gizle)", "Demodaten (eigene Programme verbergen)", "Données de démo (masquer vos programmes)", "Datos de demostración (oculta tus programas)", "Dati dimostrativi (nasconde i tuoi programmi)", "Dados de demonstração (oculta seus programas)", "Демо-данные (скрыть свои программы)";
    MenuScreenshot: "Save a screenshot", "Ekran görüntüsü kaydet", "Screenshot speichern", "Enregistrer une capture d'écran", "Guardar una captura", "Salva uno screenshot", "Salvar uma captura de tela", "Сохранить снимок экрана";
    MenuLanguage: "Language", "Dil", "Sprache", "Langue", "Idioma", "Lingua", "Idioma", "Язык";
    MenuLanguageAuto: "Follow Windows", "Windows'un dili", "Wie Windows", "Celle de Windows", "El de Windows", "Quella di Windows", "O do Windows", "Как в Windows";
    MenuAutostart: "Start as wallpaper when Windows starts", "Windows açılınca duvar kâğıdı olarak başlat", "Mit Windows als Hintergrundbild starten", "Démarrer avec Windows comme fond d'écran", "Iniciar con Windows como fondo de pantalla", "Avvia con Windows come sfondo", "Iniciar com o Windows como papel de parede", "Запускать с Windows как обои";
    MenuQuit: "Quit", "Çıkış", "Beenden", "Quitter", "Salir", "Esci", "Sair", "Выход";

    // --- backgrounds
    PlaceReef: "Coral reef", "Mercan resifi", "Korallenriff", "Récif corallien", "Arrecife de coral", "Barriera corallina", "Recife de coral", "Коралловый риф";
    PlaceKelp: "Kelp forest", "Kelp ormanı", "Kelpwald", "Forêt de kelp", "Bosque de kelp", "Foresta di kelp", "Floresta de kelp", "Лес водорослей";
    PlaceWreck: "Shipwreck", "Gemi batığı", "Schiffswrack", "Épave", "Barco hundido", "Relitto", "Navio naufragado", "Затонувший корабль";
    PlaceTemple: "Sunken temple", "Batık tapınak", "Versunkener Tempel", "Temple englouti", "Templo sumergido", "Tempio sommerso", "Templo submerso", "Затонувший храм";
    PlaceDeep: "Deep sea", "Derin deniz", "Tiefsee", "Grands fonds", "Mar profundo", "Mare profondo", "Mar profundo", "Морские глубины";

    // --- ekranlar
    MainScreen: "Main screen ({})", "Ana ekran ({})", "Hauptbildschirm ({})", "Écran principal ({})", "Pantalla principal ({})", "Schermo principale ({})", "Tela principal ({})", "Основной экран ({})";
    ScreenNumber: "Screen {} ({})", "{}. ekran ({})", "Bildschirm {} ({})", "Écran {} ({})", "Pantalla {} ({})", "Schermo {} ({})", "Tela {} ({})", "Экран {} ({})";
    ScreenNumberSide: "Screen {}, {} ({})", "{}. ekran, {} ({})", "Bildschirm {}, {} ({})", "Écran {}, {} ({})", "Pantalla {}, {} ({})", "Schermo {}, {} ({})", "Tela {}, {} ({})", "Экран {}, {} ({})";
    SideRight: "right", "sağda", "rechts", "à droite", "a la derecha", "a destra", "à direita", "справа";
    SideLeft: "left", "solda", "links", "à gauche", "a la izquierda", "a sinistra", "à esquerda", "слева";
    SideBelow: "below", "altta", "unten", "en bas", "abajo", "in basso", "abaixo", "снизу";
    SideAbove: "above", "üstte", "oben", "en haut", "arriba", "in alto", "acima", "сверху";
    AllScreens: "All screens", "Bütün ekranlar", "Alle Bildschirme", "Tous les écrans", "Todas las pantallas", "Tutti gli schermi", "Todas as telas", "Все экраны";

    // --- balık türleri
    FishSardine: "Sardine", "Sardalya", "Sardine", "Sardine", "Sardina", "Sardina", "Sardinha", "Сардина";
    FishBream: "Gilthead bream", "Çipura", "Goldbrasse", "Daurade royale", "Dorada", "Orata", "Dourada", "Дорада";
    FishClown: "Clownfish", "Palyaço balığı", "Clownfisch", "Poisson-clown", "Pez payaso", "Pesce pagliaccio", "Peixe-palhaço", "Рыба-клоун";
    FishBlueTang: "Blue tang", "Mavi cerrah balığı", "Paletten-Doktorfisch", "Chirurgien bleu", "Pez cirujano azul", "Pesce chirurgo blu", "Cirurgião-azul", "Синий хирург";
    FishYellowTang: "Yellow tang", "Sarı cerrah balığı", "Gelber Doktorfisch", "Chirurgien jaune", "Pez cirujano amarillo", "Pesce chirurgo giallo", "Cirurgião-amarelo", "Жёлтый хирург";
    FishIdol: "Moorish idol", "Mağribi idol balığı", "Halfterfisch", "Idole maure", "Ídolo moro", "Idolo moresco", "Ídolo-mourisco", "Мавританский идол";
    FishBonito: "Bonito", "Palamut", "Bonito", "Bonite", "Bonito", "Palamita", "Bonito", "Пеламида";
    FishGrouper: "Grouper", "Orfoz", "Zackenbarsch", "Mérou", "Mero", "Cernia", "Garoupa", "Групер";
    FishShark: "Blacktip reef shark", "Köpekbalığı", "Schwarzspitzen-Riffhai", "Requin à pointes noires", "Tiburón de puntas negras", "Squalo pinna nera", "Tubarão-de-pontas-negras", "Рифовая акула";
    FishWhale: "Humpback whale", "Kambur balina", "Buckelwal", "Baleine à bosse", "Ballena jorobada", "Megattera", "Baleia-jubarte", "Горбатый кит";
    FishManta: "Manta ray", "Manta vatozu", "Mantarochen", "Raie manta", "Mantarraya", "Manta", "Raia-manta", "Манта";
    FishTurtle: "Sea turtle", "Deniz kaplumbağası", "Meeresschildkröte", "Tortue de mer", "Tortuga marina", "Tartaruga marina", "Tartaruga-marinha", "Морская черепаха";

    // --- Windows'un kendi programlarının okunaklı adları
    ProgDefenderNetwork: "Defender network inspection", "Defender ağ denetimi", "Defender-Netzwerkinspektion", "Inspection réseau de Defender", "Inspección de red de Defender", "Ispezione di rete di Defender", "Inspeção de rede do Defender", "Проверка сети Defender";
    ProgWindowsSecurity: "Windows Security", "Windows Güvenliği", "Windows-Sicherheit", "Sécurité Windows", "Seguridad de Windows", "Sicurezza di Windows", "Segurança do Windows", "Безопасность Windows";
    ProgExplorer: "Windows Explorer", "Windows Gezgini", "Windows-Explorer", "Explorateur Windows", "Explorador de Windows", "Esplora risorse", "Explorador do Windows", "Проводник";
    ProgWindowManager: "Desktop Window Manager", "Masaüstü Pencere Yöneticisi", "Desktopfenster-Manager", "Gestionnaire de fenêtres du Bureau", "Administrador de ventanas del escritorio", "Gestione finestre desktop", "Gerenciador de Janelas da Área de Trabalho", "Диспетчер окон рабочего стола";
    ProgKernel: "Windows kernel", "Windows çekirdeği", "Windows-Kernel", "Noyau Windows", "Núcleo de Windows", "Kernel di Windows", "Núcleo do Windows", "Ядро Windows";
    ProgRegistry: "Registry", "Kayıt Defteri", "Registrierung", "Registre", "Registro", "Registro di sistema", "Registro", "Реестр";
    ProgMemoryCompression: "Memory compression", "Bellek sıkıştırma", "Speicherkomprimierung", "Compression de la mémoire", "Compresión de memoria", "Compressione della memoria", "Compactação de memória", "Сжатие памяти";
    ProgAuthentication: "Authentication (LSASS)", "Kimlik doğrulama (LSASS)", "Authentifizierung (LSASS)", "Authentification (LSASS)", "Autenticación (LSASS)", "Autenticazione (LSASS)", "Autenticação (LSASS)", "Проверка подлинности (LSASS)";
    ProgServiceControl: "Service control manager", "Hizmet denetçisi", "Dienststeuerungs-Manager", "Gestionnaire de contrôle des services", "Administrador de control de servicios", "Gestione controllo servizi", "Gerenciador de controle de serviços", "Диспетчер управления службами";
    ProgSubsystem: "Windows subsystem", "Windows alt sistemi", "Windows-Subsystem", "Sous-système Windows", "Subsistema de Windows", "Sottosistema Windows", "Subsistema do Windows", "Подсистема Windows";
    ProgLogon: "Windows logon", "Oturum açma", "Windows-Anmeldung", "Ouverture de session Windows", "Inicio de sesión de Windows", "Accesso a Windows", "Logon do Windows", "Вход в Windows";
    ProgAudioEngine: "Audio engine", "Ses motoru", "Audiomodul", "Moteur audio", "Motor de audio", "Motore audio", "Mecanismo de áudio", "Звуковой движок";
    ProgSearch: "Windows Search", "Windows Arama", "Windows-Suche", "Recherche Windows", "Búsqueda de Windows", "Ricerca di Windows", "Pesquisa do Windows", "Поиск Windows";
    ProgTaskManager: "Task Manager", "Görev Yöneticisi", "Task-Manager", "Gestionnaire des tâches", "Administrador de tareas", "Gestione attività", "Gerenciador de Tarefas", "Диспетчер задач";
    ProgCommandPrompt: "Command Prompt", "Komut İstemi", "Eingabeaufforderung", "Invite de commandes", "Símbolo del sistema", "Prompt dei comandi", "Prompt de Comando", "Командная строка";
    ProgConsoleHost: "Console host", "Konsol penceresi", "Konsolenfensterhost", "Hôte de la console", "Host de ventana de consola", "Host finestra console", "Host da Janela do Console", "Узел окна консоли";
    ProgVirtualMachine: "Virtual machine (WSL)", "Sanal makine (WSL)", "Virtuelle Maschine (WSL)", "Machine virtuelle (WSL)", "Máquina virtual (WSL)", "Macchina virtuale (WSL)", "Máquina virtual (WSL)", "Виртуальная машина (WSL)";
    ProgNotepad: "Notepad", "Not Defteri", "Editor", "Bloc-notes", "Bloc de notas", "Blocco note", "Bloco de Notas", "Блокнот";
    ProgThisApp: "PC Aquarium (this app)", "PC Aquarium (bu uygulama)", "PC Aquarium (diese App)", "PC Aquarium (cette application)", "PC Aquarium (esta aplicación)", "PC Aquarium (questa app)", "PC Aquarium (este aplicativo)", "PC Aquarium (это приложение)";
}

/// "Oturum açılınca" diye yazılan açılışta başlatma metinleri: macOS ve Linux'ta ortak.
#[cfg(any(target_os = "macos", target_os = "linux", test))]
const AUTOSTART_ON: [&str; COUNT] = [
    "Will start as wallpaper at login",
    "Oturum açılınca duvar kâğıdı olarak başlayacak",
    "Startet künftig bei der Anmeldung als Hintergrundbild",
    "Démarrera à l'ouverture de session comme fond d'écran",
    "Se iniciará al abrir sesión como fondo de pantalla",
    "Si avvierà al login come sfondo",
    "Vai iniciar no login como papel de parede",
    "Будет запускаться при входе как обои",
];
#[cfg(any(target_os = "macos", target_os = "linux", test))]
const MENU_AUTOSTART: [&str; COUNT] = [
    "Start as wallpaper at login",
    "Oturum açılınca duvar kâğıdı olarak başlat",
    "Bei Anmeldung als Hintergrundbild starten",
    "Démarrer à l'ouverture de session comme fond d'écran",
    "Iniciar al abrir sesión como fondo de pantalla",
    "Avvia al login come sfondo",
    "Iniciar no login como papel de parede",
    "Запускать при входе как обои",
];

/// Linux'ta, Windows'un adını taşıyan metinlerin karşılıkları.
#[cfg(any(target_os = "linux", test))]
fn linux_override(msg: Msg) -> Option<&'static [&'static str; COUNT]> {
    const FOLLOW_SYSTEM: [&str; COUNT] = [
        "Language: follows the system ({})",
        "Dil: sistemin dili ({})",
        "Sprache: wie das System ({})",
        "Langue : celle du système ({})",
        "Idioma: el del sistema ({})",
        "Lingua: quella di sistema ({})",
        "Idioma: o do sistema ({})",
        "Язык: как в системе ({})",
    ];
    const MENU_LANG_AUTO: [&str; COUNT] = ["Follow the system", "Sistemin dili", "Wie das System", "Celle du système", "El del sistema", "Quella di sistema", "O do sistema", "Как в системе"];
    match msg {
        Msg::LanguageFollowsWindows => Some(&FOLLOW_SYSTEM),
        Msg::AutostartOn => Some(&AUTOSTART_ON),
        Msg::MenuLanguageAuto => Some(&MENU_LANG_AUTO),
        Msg::MenuAutostart => Some(&MENU_AUTOSTART),
        _ => None,
    }
}

#[cfg(any(target_os = "macos", test))]
fn macos_override(msg: Msg) -> Option<&'static [&'static str; COUNT]> {
    const FOLLOW_MACOS: [&str; COUNT] = [
        "Language: follows macOS ({})",
        "Dil: macOS'un dili ({})",
        "Sprache: wie macOS ({})",
        "Langue : celle de macOS ({})",
        "Idioma: el de macOS ({})",
        "Lingua: quella di macOS ({})",
        "Idioma: o do macOS ({})",
        "Язык: как в macOS ({})",
    ];
    const HELP_WALLPAPER: [&str; COUNT] = [
        "Click the desktop: feed   ·   Middle / Option+click: startle   ·   Hover a fish: details   ·   Drag the panel: move it   ·   Settings and exit: the fish icon in the menu bar",
        "Masaüstüne tıkla: yem at   ·   Orta / Option+tık: ürküt   ·   Balığın üstüne gel: bilgi   ·   Paneli sürükle: taşı   ·   Ayarlar ve çıkış: menü çubuğundaki balık simgesi",
        "Desktop anklicken: füttern   ·   Mittel- / Wahltaste+Klick: aufscheuchen   ·   Maus auf einen Fisch: Details   ·   Panel ziehen: verschieben   ·   Einstellungen und Beenden: Fischsymbol in der Menüleiste",
        "Cliquez sur le bureau : nourrir   ·   Clic du milieu / Option+clic : effrayer   ·   Survolez un poisson : détails   ·   Glissez le panneau : déplacer   ·   Réglages et sortie : l'icône poisson dans la barre des menus",
        "Clic en el escritorio: dar de comer   ·   Clic central / Opción+clic: asustar   ·   Pasa sobre un pez: detalles   ·   Arrastra el panel: mover   ·   Ajustes y salir: el icono del pez en la barra de menús",
        "Clic sul desktop: dai da mangiare   ·   Clic centrale / Opzione+clic: spaventa   ·   Passa su un pesce: dettagli   ·   Trascina il pannello: sposta   ·   Impostazioni e uscita: l'icona del pesce nella barra dei menu",
        "Clique na área de trabalho: alimentar   ·   Clique do meio / Option+clique: assustar   ·   Passe sobre um peixe: detalhes   ·   Arraste o painel: mover   ·   Configurações e sair: o ícone do peixe na barra de menus",
        "Щелчок по рабочему столу: покормить   ·   Средний / Option+щелчок: спугнуть   ·   Наведите на рыбу: сведения   ·   Перетащите панель: переместить   ·   Настройки и выход: значок рыбы в строке меню",
    ];
    const MENU_LANG_AUTO: [&str; COUNT] = [
        "Follow macOS",
        "macOS'un dili",
        "Wie macOS",
        "Celle de macOS",
        "El de macOS",
        "Quella di macOS",
        "O do macOS",
        "Как в macOS",
    ];
    match msg {
        Msg::LanguageFollowsWindows => Some(&FOLLOW_MACOS),
        Msg::AutostartOn => Some(&AUTOSTART_ON),
        Msg::HelpWallpaper => Some(&HELP_WALLPAPER),
        Msg::MenuLanguageAuto => Some(&MENU_LANG_AUTO),
        Msg::MenuAutostart => Some(&MENU_AUTOSTART),
        _ => None,
    }
}

/// Metnin verilen dildeki karşılığı.
pub fn in_lang(msg: Msg, lang: Lang) -> &'static str {
    #[cfg(target_os = "macos")]
    if let Some(row) = macos_override(msg) {
        return row[lang.index()];
    }
    #[cfg(target_os = "linux")]
    if let Some(row) = linux_override(msg) {
        return row[lang.index()];
    }
    TABLE[msg as usize][lang.index()]
}

/// Metnin geçerli dildeki karşılığı.
pub fn text(msg: Msg) -> &'static str {
    in_lang(msg, current())
}

/// Ülke adları: (kod, [İngilizce, Türkçe, Almanca, Fransızca, İspanyolca, İtalyanca, Portekizce, Rusça]).
const COUNTRIES: &[(&str, [&str; COUNT])] = &[
    ("US", ["United States", "ABD", "USA", "États-Unis", "Estados Unidos", "Stati Uniti", "Estados Unidos", "США"]),
    ("TR", ["Türkiye", "Türkiye", "Türkei", "Turquie", "Turquía", "Turchia", "Turquia", "Турция"]),
    ("DE", ["Germany", "Almanya", "Deutschland", "Allemagne", "Alemania", "Germania", "Alemanha", "Германия"]),
    ("NL", ["Netherlands", "Hollanda", "Niederlande", "Pays-Bas", "Países Bajos", "Paesi Bassi", "Países Baixos", "Нидерланды"]),
    ("GB", ["United Kingdom", "Birleşik Krallık", "Vereinigtes Königreich", "Royaume-Uni", "Reino Unido", "Regno Unito", "Reino Unido", "Великобритания"]),
    ("FR", ["France", "Fransa", "Frankreich", "France", "Francia", "Francia", "França", "Франция"]),
    ("IE", ["Ireland", "İrlanda", "Irland", "Irlande", "Irlanda", "Irlanda", "Irlanda", "Ирландия"]),
    ("SG", ["Singapore", "Singapur", "Singapur", "Singapour", "Singapur", "Singapore", "Singapura", "Сингапур"]),
    ("JP", ["Japan", "Japonya", "Japan", "Japon", "Japón", "Giappone", "Japão", "Япония"]),
    ("RU", ["Russia", "Rusya", "Russland", "Russie", "Rusia", "Russia", "Rússia", "Россия"]),
    ("CN", ["China", "Çin", "China", "Chine", "China", "Cina", "China", "Китай"]),
    ("KR", ["South Korea", "Güney Kore", "Südkorea", "Corée du Sud", "Corea del Sur", "Corea del Sud", "Coreia do Sul", "Южная Корея"]),
    ("IN", ["India", "Hindistan", "Indien", "Inde", "India", "India", "Índia", "Индия"]),
    ("BR", ["Brazil", "Brezilya", "Brasilien", "Brésil", "Brasil", "Brasile", "Brasil", "Бразилия"]),
    ("CA", ["Canada", "Kanada", "Kanada", "Canada", "Canadá", "Canada", "Canadá", "Канада"]),
    ("AU", ["Australia", "Avustralya", "Australien", "Australie", "Australia", "Australia", "Austrália", "Австралия"]),
    ("IT", ["Italy", "İtalya", "Italien", "Italie", "Italia", "Italia", "Itália", "Италия"]),
    ("ES", ["Spain", "İspanya", "Spanien", "Espagne", "España", "Spagna", "Espanha", "Испания"]),
    ("SE", ["Sweden", "İsveç", "Schweden", "Suède", "Suecia", "Svezia", "Suécia", "Швеция"]),
    ("CH", ["Switzerland", "İsviçre", "Schweiz", "Suisse", "Suiza", "Svizzera", "Suíça", "Швейцария"]),
    ("PL", ["Poland", "Polonya", "Polen", "Pologne", "Polonia", "Polonia", "Polônia", "Польша"]),
    ("FI", ["Finland", "Finlandiya", "Finnland", "Finlande", "Finlandia", "Finlandia", "Finlândia", "Финляндия"]),
    ("NO", ["Norway", "Norveç", "Norwegen", "Norvège", "Noruega", "Norvegia", "Noruega", "Норвегия"]),
    ("DK", ["Denmark", "Danimarka", "Dänemark", "Danemark", "Dinamarca", "Danimarca", "Dinamarca", "Дания"]),
    ("BE", ["Belgium", "Belçika", "Belgien", "Belgique", "Bélgica", "Belgio", "Bélgica", "Бельгия"]),
    ("AT", ["Austria", "Avusturya", "Österreich", "Autriche", "Austria", "Austria", "Áustria", "Австрия"]),
    ("UA", ["Ukraine", "Ukrayna", "Ukraine", "Ukraine", "Ucrania", "Ucraina", "Ucrânia", "Украина"]),
    ("CZ", ["Czechia", "Çekya", "Tschechien", "Tchéquie", "Chequia", "Cechia", "Tchéquia", "Чехия"]),
    ("RO", ["Romania", "Romanya", "Rumänien", "Roumanie", "Rumanía", "Romania", "Romênia", "Румыния"]),
    ("BG", ["Bulgaria", "Bulgaristan", "Bulgarien", "Bulgarie", "Bulgaria", "Bulgaria", "Bulgária", "Болгария"]),
    ("GR", ["Greece", "Yunanistan", "Griechenland", "Grèce", "Grecia", "Grecia", "Grécia", "Греция"]),
    ("HU", ["Hungary", "Macaristan", "Ungarn", "Hongrie", "Hungría", "Ungheria", "Hungria", "Венгрия"]),
    ("PT", ["Portugal", "Portekiz", "Portugal", "Portugal", "Portugal", "Portogallo", "Portugal", "Португалия"]),
    ("LU", ["Luxembourg", "Lüksemburg", "Luxemburg", "Luxembourg", "Luxemburgo", "Lussemburgo", "Luxemburgo", "Люксембург"]),
    ("IL", ["Israel", "İsrail", "Israel", "Israël", "Israel", "Israele", "Israel", "Израиль"]),
    ("AE", ["UAE", "BAE", "VAE", "EAU", "EAU", "EAU", "EAU", "ОАЭ"]),
    ("SA", ["Saudi Arabia", "Suudi Arabistan", "Saudi-Arabien", "Arabie saoudite", "Arabia Saudí", "Arabia Saudita", "Arábia Saudita", "Саудовская Аравия"]),
    ("EG", ["Egypt", "Mısır", "Ägypten", "Égypte", "Egipto", "Egitto", "Egito", "Египет"]),
    ("ZA", ["South Africa", "Güney Afrika", "Südafrika", "Afrique du Sud", "Sudáfrica", "Sudafrica", "África do Sul", "ЮАР"]),
    ("MX", ["Mexico", "Meksika", "Mexiko", "Mexique", "México", "Messico", "México", "Мексика"]),
    ("AR", ["Argentina", "Arjantin", "Argentinien", "Argentine", "Argentina", "Argentina", "Argentina", "Аргентина"]),
    ("CL", ["Chile", "Şili", "Chile", "Chili", "Chile", "Cile", "Chile", "Чили"]),
    ("CO", ["Colombia", "Kolombiya", "Kolumbien", "Colombie", "Colombia", "Colombia", "Colômbia", "Колумбия"]),
    ("PE", ["Peru", "Peru", "Peru", "Pérou", "Perú", "Perù", "Peru", "Перу"]),
    ("ID", ["Indonesia", "Endonezya", "Indonesien", "Indonésie", "Indonesia", "Indonesia", "Indonésia", "Индонезия"]),
    ("MY", ["Malaysia", "Malezya", "Malaysia", "Malaisie", "Malasia", "Malaysia", "Malásia", "Малайзия"]),
    ("TH", ["Thailand", "Tayland", "Thailand", "Thaïlande", "Tailandia", "Thailandia", "Tailândia", "Таиланд"]),
    ("VN", ["Vietnam", "Vietnam", "Vietnam", "Viêt Nam", "Vietnam", "Vietnam", "Vietnã", "Вьетнам"]),
    ("PH", ["Philippines", "Filipinler", "Philippinen", "Philippines", "Filipinas", "Filippine", "Filipinas", "Филиппины"]),
    ("HK", ["Hong Kong", "Hong Kong", "Hongkong", "Hong Kong", "Hong Kong", "Hong Kong", "Hong Kong", "Гонконг"]),
    ("TW", ["Taiwan", "Tayvan", "Taiwan", "Taïwan", "Taiwán", "Taiwan", "Taiwan", "Тайвань"]),
    ("NZ", ["New Zealand", "Yeni Zelanda", "Neuseeland", "Nouvelle-Zélande", "Nueva Zelanda", "Nuova Zelanda", "Nova Zelândia", "Новая Зеландия"]),
    ("EE", ["Estonia", "Estonya", "Estland", "Estonie", "Estonia", "Estonia", "Estônia", "Эстония"]),
    ("LV", ["Latvia", "Letonya", "Lettland", "Lettonie", "Letonia", "Lettonia", "Letônia", "Латвия"]),
    ("LT", ["Lithuania", "Litvanya", "Litauen", "Lituanie", "Lituania", "Lituania", "Lituânia", "Литва"]),
    ("IS", ["Iceland", "İzlanda", "Island", "Islande", "Islandia", "Islanda", "Islândia", "Исландия"]),
    ("AZ", ["Azerbaijan", "Azerbaycan", "Aserbaidschan", "Azerbaïdjan", "Azerbaiyán", "Azerbaigian", "Azerbaijão", "Азербайджан"]),
    ("GE", ["Georgia", "Gürcistan", "Georgien", "Géorgie", "Georgia", "Georgia", "Geórgia", "Грузия"]),
    ("AM", ["Armenia", "Ermenistan", "Armenien", "Arménie", "Armenia", "Armenia", "Armênia", "Армения"]),
    ("KZ", ["Kazakhstan", "Kazakistan", "Kasachstan", "Kazakhstan", "Kazajistán", "Kazakistan", "Cazaquistão", "Казахстан"]),
    ("IR", ["Iran", "İran", "Iran", "Iran", "Irán", "Iran", "Irã", "Иран"]),
    ("IQ", ["Iraq", "Irak", "Irak", "Irak", "Irak", "Iraq", "Iraque", "Ирак"]),
    ("PK", ["Pakistan", "Pakistan", "Pakistan", "Pakistan", "Pakistán", "Pakistan", "Paquistão", "Пакистан"]),
    ("BD", ["Bangladesh", "Bangladeş", "Bangladesch", "Bangladesh", "Bangladés", "Bangladesh", "Bangladesh", "Бангладеш"]),
    ("NG", ["Nigeria", "Nijerya", "Nigeria", "Nigeria", "Nigeria", "Nigeria", "Nigéria", "Нигерия"]),
    ("KE", ["Kenya", "Kenya", "Kenia", "Kenya", "Kenia", "Kenya", "Quênia", "Кения"]),
    ("MA", ["Morocco", "Fas", "Marokko", "Maroc", "Marruecos", "Marocco", "Marrocos", "Марокко"]),
    ("RS", ["Serbia", "Sırbistan", "Serbien", "Serbie", "Serbia", "Serbia", "Sérvia", "Сербия"]),
    ("HR", ["Croatia", "Hırvatistan", "Kroatien", "Croatie", "Croacia", "Croazia", "Croácia", "Хорватия"]),
    ("SK", ["Slovakia", "Slovakya", "Slowakei", "Slovaquie", "Eslovaquia", "Slovacchia", "Eslováquia", "Словакия"]),
    ("SI", ["Slovenia", "Slovenya", "Slowenien", "Slovénie", "Eslovenia", "Slovenia", "Eslovênia", "Словения"]),
    ("CY", ["Cyprus", "Kıbrıs", "Zypern", "Chypre", "Chipre", "Cipro", "Chipre", "Кипр"]),
    ("BY", ["Belarus", "Belarus", "Belarus", "Biélorussie", "Bielorrusia", "Bielorussia", "Bielorrússia", "Беларусь"]),
    ("QA", ["Qatar", "Katar", "Katar", "Qatar", "Catar", "Qatar", "Catar", "Катар"]),
    // Yerel ağ için ayrılmış kod (bkz. `sys::CC_LAN`).
    ("LN", ["Local network", "Yerel ağ", "Lokales Netzwerk", "Réseau local", "Red local", "Rete locale", "Rede local", "Локальная сеть"]),
];

/// Ülkenin adı; listede yoksa iki harfli kodu.
pub fn country_name(code: u16, lang: Lang) -> String {
    if code == 0 {
        return in_lang(Msg::UnknownCountry, lang).to_string();
    }
    let letters = [(code >> 8) as u8, (code & 255) as u8];
    match COUNTRIES.iter().find(|(c, _)| c.as_bytes() == letters) {
        Some((_, names)) => names[lang.index()].to_string(),
        None => String::from_utf8_lossy(&letters).to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn holes(s: &str) -> usize {
        s.matches("{}").count()
    }

    #[test]
    fn every_text_exists_in_every_language() {
        assert_eq!(TABLE.len(), KEYS.len());
        for (row, key) in TABLE.iter().zip(KEYS) {
            for lang in ALL {
                let t = row[lang.index()];
                assert!(!t.trim().is_empty(), "{key}: {lang:?} çevirisi boş");
                assert_eq!(t, t.trim(), "{key}: {lang:?} çevirisinin başında ya da sonunda boşluk var");
                // Yer tutucular her dilde aynı sayıda olmalı; yoksa bir değer yazılmadan kalır.
                assert_eq!(holes(t), holes(row[0]), "{key}: {lang:?} çevirisinde yer tutucu sayısı farklı");
                assert!(!t.contains('{') || holes(t) > 0, "{key}: {lang:?} çevirisinde bozuk yer tutucu");
            }
        }
    }

    #[test]
    fn countries_are_named_in_every_language() {
        for (code, names) in COUNTRIES {
            assert_eq!(code.len(), 2);
            for lang in ALL {
                assert!(!names[lang.index()].trim().is_empty(), "{code}: {lang:?} adı boş");
            }
        }
        // Kodlar yinelenmez.
        let mut codes: Vec<&str> = COUNTRIES.iter().map(|c| c.0).collect();
        codes.sort();
        codes.dedup();
        assert_eq!(codes.len(), COUNTRIES.len());
        let de = (b'D' as u16) << 8 | b'E' as u16;
        assert_eq!(country_name(de, Lang::Tr), "Almanya");
        assert_eq!(country_name(de, Lang::En), "Germany");
        assert_eq!(country_name(de, Lang::De), "Deutschland");
        assert_eq!(country_name(de, Lang::Ru), "Германия");
        // Listede olmayan ülke kodu olduğu gibi yazılır; bilinmeyen adres ayrı bir metindir.
        assert_eq!(country_name((b'X' as u16) << 8 | b'Q' as u16, Lang::Fr), "XQ");
        assert_eq!(country_name(0, Lang::Es), "Desconocido");
    }

    #[test]
    fn codes_and_windows_language_numbers_map_to_languages() {
        for lang in ALL {
            assert_eq!(Lang::from_code(lang.code()), Some(lang));
            assert_eq!(choice_from_code(lang.index() as u8 + 1), Some(lang));
            assert!(!lang.native_name().is_empty());
        }
        assert_eq!(Lang::from_code(" DE "), Some(Lang::De));
        assert_eq!(Lang::from_code("xx"), None);
        assert_eq!(choice_from_code(0), None);
        assert_eq!(choice_from_code(99), None);
        // Windows dil numaraları: alt 10 bit dili, üstü bölgeyi verir (0x0407 Almanca-Almanya,
        // 0x0C07 Almanca-Avusturya, 0x0416 Portekizce-Brezilya, 0x0816 Portekizce-Portekiz).
        assert_eq!(Lang::from_windows(0x041f), Some(Lang::Tr));
        assert_eq!(Lang::from_windows(0x0407), Some(Lang::De));
        assert_eq!(Lang::from_windows(0x0c07), Some(Lang::De));
        assert_eq!(Lang::from_windows(0x040c), Some(Lang::Fr));
        assert_eq!(Lang::from_windows(0x0c0a), Some(Lang::Es));
        assert_eq!(Lang::from_windows(0x0410), Some(Lang::It));
        assert_eq!(Lang::from_windows(0x0416), Some(Lang::Pt));
        assert_eq!(Lang::from_windows(0x0816), Some(Lang::Pt));
        assert_eq!(Lang::from_windows(0x0419), Some(Lang::Ru));
        assert_eq!(Lang::from_windows(0x0809), Some(Lang::En));
        // Desteklenmeyen dil (Japonca): seçim yapılmaz, çağıran İngilizceye döner.
        assert_eq!(Lang::from_windows(0x0411), None);
        // Tuşla dolaşınca bütün diller sırayla gelir ve başa dönülür.
        let mut seen = vec![Lang::En];
        while seen.len() < COUNT {
            seen.push(seen.last().unwrap().next());
        }
        assert_eq!(seen, ALL.to_vec());
        assert_eq!(Lang::Ru.next(), Lang::En);
    }

    #[test]
    fn placeholders_are_filled_in_order() {
        assert_eq!(fill("{} joined the tank", &["Paint"]), "Paint joined the tank");
        assert_eq!(fill(in_lang(Msg::ScreenNumberSide, Lang::Tr), &["2", "sağda", "1920×1080"]), "2. ekran, sağda (1920×1080)");
        assert_eq!(fill(in_lang(Msg::StatsLine, Lang::Ru), &["250", "104", "134"]), "Процессы: 250  ·  Рыбы: 104  ·  Соединения: 134");
        // Eksik değer boş kalır, fazlası yok sayılır; yer tutucu olmayan metin değişmez.
        assert_eq!(fill("{} / {}", &["1"]), "1 / ");
        assert_eq!(fill("Quit", &["x"]), "Quit");
    }

    #[test]
    fn numbers_follow_the_language() {
        assert_eq!(number(Lang::En, 2.7, 2), "2.70");
        assert_eq!(number(Lang::Tr, 2.7, 2), "2,70");
        assert_eq!(number(Lang::De, 24.25, 1), "24,2");
        assert_eq!(percent(Lang::En, 42.0), "42%");
        assert_eq!(percent(Lang::Tr, 42.0), "%42");
        assert_eq!(percent(Lang::Fr, 5.94), "5,9%");
        assert_eq!(percent(Lang::Ru, 70.0), "70%");
    }

    #[test]
    fn a_chosen_language_overrides_windows_and_can_be_released() {
        // Genel durumu değiştiren tek sınama budur; ötekiler dili açıkça verir.
        set(Some(Lang::De));
        assert_eq!((choice(), current(), choice_code()), (Some(Lang::De), Lang::De, 3));
        assert_eq!(text(Msg::MenuQuit), "Beenden");
        set(Some(Lang::Tr));
        assert_eq!(text(Msg::Memory), "Bellek");
        // Seçim bırakılınca yeniden Windows'un dili geçerli olur.
        set(None);
        assert_eq!((choice(), choice_code()), (None, 0));
        assert_eq!(current(), system());
    }

    #[test]
    fn macos_texts_and_locale_tags_are_consistent() {
        for msg in [Msg::LanguageFollowsWindows, Msg::AutostartOn, Msg::HelpWallpaper, Msg::MenuLanguageAuto, Msg::MenuAutostart] {
            let row = macos_override(msg).unwrap();
            let base = TABLE[msg as usize];
            for lang in ALL {
                let t = row[lang.index()];
                assert!(!t.trim().is_empty());
                assert_eq!(t, t.trim());
                assert_eq!(holes(t), holes(base[0]));
            }
        }
        assert_eq!(Lang::from_locale("tr-TR"), Some(Lang::Tr));
        assert_eq!(Lang::from_locale("pt_BR.UTF-8"), Some(Lang::Pt));
        assert_eq!(Lang::from_locale("ja-JP"), None);
    }

    #[test]
    fn linux_texts_do_not_mention_windows() {
        for msg in [Msg::LanguageFollowsWindows, Msg::AutostartOn, Msg::MenuLanguageAuto, Msg::MenuAutostart] {
            let row = linux_override(msg).unwrap();
            let base = TABLE[msg as usize];
            for lang in ALL {
                let t = row[lang.index()];
                assert!(!t.trim().is_empty());
                assert_eq!(t, t.trim());
                assert_eq!(holes(t), holes(base[0]));
                assert!(!t.contains("Windows") && !t.contains("macOS"), "{msg:?}: {lang:?}");
            }
        }
        assert!(linux_override(Msg::MenuQuit).is_none());
    }

    #[test]
    fn the_system_language_follows_the_locale_variables() {
        // LANGUAGE bir öncelik listesidir: desteklenen ilk dil.
        assert_eq!(system_from(Some("tr:en"), Some("en_US.UTF-8")), Lang::Tr);
        assert_eq!(system_from(Some("ja:de_AT:en"), None), Lang::De);
        // Yoksa yerel ayar: "pt_BR.UTF-8", "ru_RU", "de_DE@euro".
        assert_eq!(system_from(None, Some("pt_BR.UTF-8")), Lang::Pt);
        assert_eq!(system_from(None, Some("ru_RU")), Lang::Ru);
        assert_eq!(system_from(None, Some("de_DE@euro")), Lang::De);
        // Desteklenmeyen dil, "C" yerel ayarı ya da hiçbir şey: İngilizce.
        assert_eq!(system_from(None, Some("ja_JP.UTF-8")), Lang::En);
        assert_eq!(system_from(Some("ja"), Some("C")), Lang::En);
        assert_eq!(system_from(None, None), Lang::En);
    }
}
