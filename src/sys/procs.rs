//! Çalışan programların örneklenmesi: ad, bellek, işlemci, bağlantılar.
//!
//! Aynı programın bütün süreçleri tek balıkta toplanır (Chrome'un onlarca süreci tek balinadır);
//! Windows'un hizmet barındırıcıları (svchost) ise tek tek sürü üyesi olur. Linux'ta onların
//! karşılığı arka plan hizmetleridir (systemd birimleri).

use super::geo::Geo;
use crate::lang::{Lang, Msg};
use super::{Category, ProcEntry, Snapshot};
use std::collections::{HashMap, HashSet};
#[cfg(any(not(any(target_os = "macos", target_os = "linux")), test))]
use std::ffi::OsString;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::{Duration, Instant};
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
#[cfg(any(target_os = "macos", target_os = "linux"))]
use sysinfo::System;

/// Tek başına yüzen balık sayısının üst sınırı; gerisi sürüye katılır.
pub const MAX_SOLO: usize = 48;
pub const MAX_SCHOOL: usize = 90;

/// Tanınmayan bir programın tek başına yüzmesi için gereken en az bellek (MB). Bunun altındaki
/// yardımcılar kitaplıklarını yükleyip beklemektedir; sürüye katılırlar.
const SOLO_MIN_MB: f32 = 1.0;

/// Linux: tanınmayan bir arka plan hizmeti bundan küçükse (MB) sürüye katılır; büyükse öteki
/// programlar gibi kendi balığını alabilir.
#[cfg(target_os = "linux")]
const SERVICE_SOLO_MB: f32 = 100.0;

/// Program adından (küçük harf, uzantısız) tür ailesini çıkarır.
pub fn categorize(n: &str) -> Category {
    const BROWSER: &[&str] = &[
        "chrome", "google chrome", "msedge", "microsoft edge", "firefox", "opera", "opera_gx", "opera gx", "brave", "brave browser", "vivaldi", "arc", "safari", "orion", "iexplore", "chromium", "zen", "zen browser", "librewolf", "browser", "msedgewebview2", "waterfox", "thorium", "tor",
        "com.apple.webkit.webcontent", "com.apple.webkit.networking", "com.apple.webkit.gpu", "webkit",
        "firefox-esr", "firefox-bin", "chromium-browser", "google-chrome", "brave-browser", "vivaldi-bin", "microsoft-edge", "epiphany", "falkon", "konqueror", "floorp", "zen-bin", "midori", "qutebrowser", "thorium-browser", "palemoon", "angelfish",
    ];
    const SECURITY: &[&str] = &[
        "msmpeng", "nissrv", "mpdefendercoreservice", "securityhealthservice", "securityhealthsystray", "smartscreen", "sgrmbroker", "mssense", "sensendr", "avp", "avpui", "avgsvc", "avgui", "avastsvc", "avastui", "bdservicehost", "bdagent",
        "ekrn", "egui", "mbam", "mbamservice", "mcshield", "nortonsecurity", "sophosui", "wrsa", "msseces", "360tray",
        "xprotect", "xprotectservice", "xprotectbehaviorservice", "mrt", "endpointsecurityd", "littlesnitch", "little snitch", "lulu", "falcon", "sentinelone",
        "clamd", "freshclam", "clamscan", "fail2ban-server", "firewalld", "opensnitchd", "opensnitch-ui", "wdavdaemon", "mdatp", "falcon-sensor", "falcond", "osqueryd", "wazuh-agentd", "auditd", "keepassxc", "bitwarden", "1password",
    ];
    const DEV: &[&str] = &[
        "code", "visual studio code", "devenv", "xcode", "xcodebuild", "sourcekit-lsp", "idea64", "intellij idea", "pycharm64", "pycharm", "clion64", "clion", "rider64", "rider", "webstorm64", "webstorm", "goland64", "goland", "rustrover64", "rustrover", "studio64", "android studio", "phpstorm64", "phpstorm", "datagrip64", "datagrip",
        "cargo", "rustc", "rust-analyzer", "rust-analyzer-proc-macro-srv", "node", "python", "pythonw", "python3", "java", "javaw",
        "dotnet", "git", "bash", "sh", "zsh", "fish", "powershell", "pwsh", "cmd", "conhost", "windowsterminal", "terminal", "iterm2", "ghostty", "warp", "kitty", "openconsole", "wsl", "wslhost", "wslservice", "vmmem", "vmmemwsl", "vmwp",
        "docker", "dockerd", "com.docker.backend", "docker desktop", "orbstack", "colima", "podman", "qemu-system-aarch64",
        "cursor", "windsurf", "antigravity ide", "agy", "zed", "sublime_text", "sublime text", "notepad++", "gh", "msbuild", "cl", "link", "clang", "clangd", "swift", "swift-frontend", "gcc", "go", "deno", "bun", "php", "ruby", "perl", "postgres", "pg_ctl", "mysqld", "redis-server", "mongod", "sqlservr", "nginx",
        "httpd", "vbcscompiler", "servicehub.host.dotnet.x64", "ollama", "codex", "electron", "gitkraken", "postman", "insomnia", "pgadmin4", "dbeaver", "alacritty", "wezterm", "wezterm-gui", "nvim", "vim", "uv", "uvx", "pip", "npm", "pnpm", "yarn", "odoo-bin", "ngrok", "mcp-for-blender", "wsl-pro-service",
        "code-oss", "codium", "vscodium", "emacs", "emacs-gtk", "kate", "geany", "gnome-builder", "kdevelop", "gnome-terminal-server", "gnome-terminal", "konsole", "xterm", "foot", "tilix", "terminator", "xfce4-terminal", "ptyxis", "kgx", "tmux", "screen", "dash", "ssh", "sshd",
        "containerd", "containerd-shim-runc-v2", "runc", "conmon", "buildkitd", "kubelet", "k3s", "qemu-system-x86_64", "qemu-kvm", "virt-manager", "libvirtd", "virtqemud", "virtualboxvm", "virtualbox", "vboxsvc", "vmware", "vmware-vmx", "gnome-boxes",
        "cc1", "cc1plus", "g++", "ld", "lld", "make", "cmake", "ninja", "gdb", "lldb", "mariadbd", "apache2", "php-fpm", "memcached", "jupyter-lab", "jupyter-notebook", "idea", "pycharm", "clion", "webstorm", "goland", "rustrover", "rider", "phpstorm", "datagrip", "studio", "jetbrains-toolbox",
        "lapce", "helix", "hx", "nano", "meld", "lazygit", "distrobox", "toolbox",
    ];
    const CHAT: &[&str] = &[
        "discord", "slack", "teams", "ms-teams", "msteams", "microsoft teams", "telegram", "whatsapp", "whatsapp.root", "signal", "skype", "zoom", "zoom.us", "thunderbird", "outlook", "olk", "microsoft outlook", "element", "viber", "wechat", "line", "messenger", "messages", "mail", "facetime", "hxoutlook", "mailspring",
        "chatgpt", "copilot", "copilotapp", "copilotapphost", "copilot-runtime", "lm studio", "perplexity", "gemini",
        "telegram-desktop", "signal-desktop", "element-desktop", "teams-for-linux", "skypeforlinux", "thunderbird-bin", "betterbird", "evolution", "geary", "kmail", "claws-mail", "whatsapp-for-linux", "zapzap", "mattermost-desktop", "rocketchat-desktop", "fractal", "nheko", "neochat", "hexchat",
        "konversation", "polari", "pidgin", "dino", "gajim", "mumble", "vesktop", "webcord", "legcord", "ferdium", "discordcanary", "discordptb",
    ];
    const MEDIA: &[&str] = &[
        "spotify", "vlc", "iina", "wmplayer", "mpc-hc64", "mpc-be64", "mpv", "itunes", "music", "applemusic", "apple music", "tv", "photos", "podcasts", "quicktime player", "musicbee", "foobar2000", "obs", "obs64", "obs studio", "steam", "steam_osx", "steamwebhelper", "steamservice", "epicgameslauncher", "epicwebhelper", "battle.net", "riotclientservices",
        "riotclientux", "leagueclient", "leagueclientux", "valorant", "gamebar", "gamebarftserver", "xboxpcapp", "xboxpcappft", "gamingservices", "video.ui", "microsoft.media.player", "netflix", "tidal", "deezer", "potplayermini64", "kmplayer",
        "audiodg", "origin", "eadesktop", "ubisoftconnect", "upc", "galaxyclient", "streamlabs obs", "twitch", "audacity", "winamp", "logic pro", "garageband",
        "celluloid", "totem", "showtime", "rhythmbox", "audacious", "clementine", "strawberry", "elisa", "amberol", "lollypop", "gnome-music", "haruna", "smplayer", "kodi", "kodi.bin", "jellyfin", "plexmediaserver", "ffmpeg", "ffplay", "ghb", "stremio", "freetube", "cider", "mpd", "cmus",
        "lutris", "heroic", "bottles", "gamescope", "gamemoded", "wine", "wine64", "wineserver", "wine-preloader", "wine64-preloader", "retroarch", "minecraft-launcher", "prismlauncher", "pipewire", "pipewire-pulse", "wireplumber", "pulseaudio", "easyeffects", "pavucontrol",
    ];
    const OFFICE: &[&str] = &[
        "winword", "microsoft word", "excel", "microsoft excel", "powerpnt", "microsoft powerpoint", "onenote", "microsoft onenote", "msaccess", "mspub", "visio", "acrobat", "acrord32", "foxitpdfreader", "sumatrapdf", "notepad", "wordpad", "textedit", "pages", "numbers", "keynote", "preview", "notes", "reminders", "calendar", "books", "soffice", "soffice.bin",
        "onedrive", "dropbox", "googledrivefs", "google drive", "icloud drive", "notion", "obsidian", "evernote", "calculatorapp", "calculator", "mspaint", "snippingtool", "microsoft.notes", "todo", "officeclicktorun", "msoia", "sdxhelper", "filecoauth", "onenotem", "wps", "et", "wpp", "typora", "logseq", "anki", "calibre", "raycast", "alfred",
        "libreoffice", "soffice", "evince", "okular", "papers", "atril", "xreader", "zathura", "gnome-calculator", "kcalc", "gnome-calendar", "gnome-contacts", "gnome-text-editor", "gedit", "kwrite", "mousepad", "xed", "pluma", "eog", "loupe", "gwenview", "ristretto", "shotwell", "gthumb",
        "simple-scan", "xournalpp", "joplin", "zotero", "onlyoffice-desktopeditors", "desktopeditors", "abiword", "gnumeric", "nextcloud", "megasync", "insync", "syncthing", "rclone", "file-roller", "ark", "gnome-disks", "gparted", "baobab", "korganizer", "flameshot", "spectacle", "kolourpaint",
        "foliate", "marktext", "ghostwriter",
    ];
    const CORE: &[&str] = &[
        "system", "registry", "memory compression", "memcompression", "explorer", "lsass", "services", "csrss", "wininit", "winlogon", "smss", "secure system", "lsaiso",
        "kernel_task", "launchd", "finder", "dock", "spotlight", "mds", "mds_stores", "loginwindow", "systemuiserver", "control center", "controlcenter", "notification center", "notificationcenter", "activity monitor", "system settings", "cfprefsd", "distnoted", "trustd", "securityd", "coreaudiod", "bluetoothd", "airportd", "configd", "powerd", "notifyd", "opendirectoryd", "fseventsd", "logd", "syslogd",
        "systemd", "init", "openrc-init", "runit", "elogind", "gnome-session-binary", "gnome-session", "plasmashell", "ksmserver", "plasma_session", "startplasma-wayland", "startplasma-x11", "xfce4-session", "xfce4-panel", "xfdesktop", "mate-session", "mate-panel", "lxqt-session", "lxqt-panel",
        "cinnamon-session", "cinnamon-session-binary", "budgie-panel", "nautilus", "dolphin", "thunar", "nemo", "nemo-desktop", "caja", "pcmanfm", "pcmanfm-qt", "gdm3", "gdm", "sddm", "lightdm", "greetd", "waybar", "polybar", "gnome-control-center", "systemsettings", "gnome-software",
        "plasma-discover", "snap-store",
    ];
    const GRAPHICS: &[&str] = &[
        "dwm", "windowserver", "nvcontainer", "nvdisplay.container", "nvidia share", "nvidia overlay", "nvidia web helper", "nvsphelper64", "nvidia app", "amdrsserv", "radeonsoftware", "amdrssrcext", "atieclxx", "atiesrxx", "amdow", "amdfendrsr", "igfxem", "igfxcuiservice",
        "blender", "photoshop", "adobe photoshop", "illustrator", "adobe illustrator", "afterfx", "after effects", "adobe premiere pro", "premiere pro", "gimp-2.10", "gimp-3", "gimp", "krita", "figma", "sketch", "pixelmator pro", "affinity photo", "affinity designer", "paintdotnet", "unity", "unrealeditor", "resolve", "davinci resolve", "final cut pro", "motion", "compressor", "inkscape", "lightroom", "substance 3d painter", "houdini", "maya", "3dsmax",
        "clipstudiopaint", "aseprite", "godot",
        "xorg", "x", "xwayland", "gnome-shell", "mutter", "mutter-x11-frames", "kwin_wayland", "kwin_x11", "cinnamon", "muffin", "xfwm4", "marco", "metacity", "openbox", "i3", "sway", "hyprland", "wayfire", "labwc", "river", "niri", "weston", "cosmic-comp", "picom", "compton", "compiz",
        "bspwm", "awesome", "dwm", "qtile", "xmonad", "budgie-wm", "gala", "enlightenment", "icewm", "fluxbox", "nvidia-settings", "darktable", "rawtherapee", "kdenlive", "shotcut", "openshot", "pitivi", "freecad", "librecad", "openscad", "kicad", "digikam", "scribus", "godot4",
    ];
    let has = |list: &[&str]| list.contains(&n);
    if n == "svchost" {
        Category::SystemHost
    } else if has(BROWSER) {
        Category::Browser
    } else if has(SECURITY) {
        Category::Security
    } else if has(GRAPHICS) {
        Category::Graphics
    } else if has(DEV) {
        Category::Dev
    } else if has(CHAT) {
        Category::Chat
    } else if has(MEDIA) {
        Category::Media
    } else if has(OFFICE) {
        Category::Office
    } else if has(CORE) {
        Category::Core
    } else {
        Category::Other
    }
}

/// Bilinen programların okunaklı adı: (Türkçe, İngilizce).
/// Bir programın okunaklı adı: ya her dilde aynıdır ya da çeviri tablosundan gelir.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Name {
    Fixed(&'static str),
    Text(Msg),
}

impl Name {
    pub fn get(self, lang: Lang) -> &'static str {
        match self {
            Name::Fixed(s) => s,
            Name::Text(m) => crate::lang::in_lang(m, lang),
        }
    }
}

pub fn friendly(n: &str) -> Option<Name> {
    let both = |s: &'static str| Some(Name::Fixed(s));
    let text = |m: Msg| Some(Name::Text(m));
    match n {
        "chrome" => both("Google Chrome"),
        "msedge" => both("Microsoft Edge"),
        "firefox" => both("Firefox"),
        "opera" | "opera_gx" => both("Opera"),
        "brave" => both("Brave"),
        "vivaldi" => both("Vivaldi"),
        "msedgewebview2" => both("Edge WebView2"),
        "msmpeng" | "mpdefendercoreservice" => both("Windows Defender"),
        "nissrv" => text(Msg::ProgDefenderNetwork),
        "securityhealthservice" | "securityhealthsystray" => text(Msg::ProgWindowsSecurity),
        "smartscreen" => both("SmartScreen"),
        "explorer" => text(Msg::ProgExplorer),
        "dwm" => text(Msg::ProgWindowManager),
        "system" => text(Msg::ProgKernel),
        "registry" => text(Msg::ProgRegistry),
        "memory compression" | "memcompression" => text(Msg::ProgMemoryCompression),
        "lsass" => text(Msg::ProgAuthentication),
        "services" => text(Msg::ProgServiceControl),
        "csrss" => text(Msg::ProgSubsystem),
        "winlogon" => text(Msg::ProgLogon),
        "audiodg" => text(Msg::ProgAudioEngine),
        "searchhost" | "searchindexer" => text(Msg::ProgSearch),
        "taskmgr" => text(Msg::ProgTaskManager),
        "code" => both("Visual Studio Code"),
        "devenv" => both("Visual Studio"),
        "windowsterminal" => both("Windows Terminal"),
        "powershell" | "pwsh" => both("PowerShell"),
        "cmd" => text(Msg::ProgCommandPrompt),
        "conhost" | "openconsole" => text(Msg::ProgConsoleHost),
        "node" => both("Node.js"),
        "python" | "pythonw" | "python3" => both("Python"),
        "java" | "javaw" => both("Java"),
        "vmmem" | "vmmemwsl" => text(Msg::ProgVirtualMachine),
        "docker desktop" | "com.docker.backend" | "dockerd" => both("Docker"),
        "chatgpt" => both("ChatGPT"),
        "copilotapp" | "copilot" => both("Copilot"),
        "lm studio" => both("LM Studio"),
        "anydesk" => both("AnyDesk"),
        "postgres" => both("PostgreSQL"),
        "cursor" => both("Cursor"),
        "discord" => both("Discord"),
        "slack" => both("Slack"),
        "teams" | "ms-teams" | "msteams" => both("Microsoft Teams"),
        "telegram" => both("Telegram"),
        "whatsapp" | "whatsapp.root" => both("WhatsApp"),
        "zoom" => both("Zoom"),
        "outlook" | "olk" | "hxoutlook" => both("Outlook"),
        "thunderbird" => both("Thunderbird"),
        "spotify" => both("Spotify"),
        "steam" | "steamwebhelper" | "steamservice" => both("Steam"),
        "vlc" => both("VLC"),
        "obs64" => both("OBS Studio"),
        "winword" => both("Word"),
        "excel" => both("Excel"),
        "powerpnt" => both("PowerPoint"),
        "onenote" => both("OneNote"),
        "onedrive" => both("OneDrive"),
        "notepad" => text(Msg::ProgNotepad),
        "mspaint" => both("Paint"),
        "blender" => both("Blender"),
        "photoshop" => both("Photoshop"),
        "pc-aquarium" => text(Msg::ProgThisApp),
        "com.apple.webkit.webcontent" | "com.apple.webkit.networking" | "com.apple.webkit.gpu" => both("Safari (WebKit)"),
        "steam_osx" => both("Steam"),
        "zoom.us" => both("Zoom"),
        "firefox-esr" | "firefox-bin" => both("Firefox"),
        "chromium" | "chromium-browser" => both("Chromium"),
        "google-chrome" => both("Google Chrome"),
        "brave-browser" => both("Brave"),
        "vivaldi-bin" => both("Vivaldi"),
        "microsoft-edge" => both("Microsoft Edge"),
        "thunderbird-bin" => both("Thunderbird"),
        "telegram-desktop" => both("Telegram"),
        "signal-desktop" => both("Signal"),
        "element-desktop" => both("Element"),
        "code-oss" => both("Code - OSS"),
        "codium" | "vscodium" => both("VSCodium"),
        "soffice.bin" | "soffice" | "libreoffice" => both("LibreOffice"),
        "gnome-shell" => both("GNOME Shell"),
        "plasmashell" => both("KDE Plasma"),
        "kwin_wayland" | "kwin_x11" => both("KWin"),
        "xorg" | "x" => both("X.Org"),
        "xwayland" => both("Xwayland"),
        "nautilus" => both("GNOME Files"),
        "gnome-terminal-server" | "gnome-terminal" => both("GNOME Terminal"),
        "gnome-control-center" => both("GNOME Settings"),
        "gnome-software" => both("GNOME Software"),
        "gnome-system-monitor" => both("GNOME System Monitor"),
        "pipewire" | "pipewire-pulse" => both("PipeWire"),
        "wireplumber" => both("WirePlumber"),
        "pulseaudio" => both("PulseAudio"),
        "virtualboxvm" | "virtualbox" => both("VirtualBox"),
        "qemu-system-x86_64" | "qemu-kvm" => both("QEMU"),
        "obs" => both("OBS Studio"),
        _ => None,
    }
}

/// "chrome.exe" → "chrome"
pub fn stem(name: &str) -> String {
    let lower = name.to_lowercase();
    lower.strip_suffix(".exe").map(|s| s.to_string()).unwrap_or(lower)
}

/// svchost komut satırından hizmetin adını çıkarır: `-s Hizmet`, yoksa `-k grup`.
#[cfg(any(not(any(target_os = "macos", target_os = "linux")), test))]
fn service_from_cmd(cmd: &[OsString]) -> String {
    let args: Vec<String> = cmd.iter().map(|a| a.to_string_lossy().to_string()).collect();
    for flag in ["-s", "-k"] {
        if let Some(i) = args.iter().position(|a| a.eq_ignore_ascii_case(flag)) {
            if let Some(v) = args.get(i + 1) {
                return v.clone();
            }
        }
    }
    String::new()
}

#[derive(Default)]
struct Group {
    name: String,
    mem: u64,
    cpu: f32,
    procs: u32,
    top_pid: u32,
    top_mem: u64,
    pids: Vec<u32>,
}

#[cfg(target_os = "macos")]
struct MacProc {
    start_abstime: u64,
    cpu_ns: u64,
    name: String,
}

pub struct Sampler {
    networks: sysinfo::Networks,
    network_time: Option<Instant>,
    #[cfg(windows)]
    gpu: Option<super::gpu::Monitor>,
    sys: System,
    geo: Option<Geo>,
    cores: f32,
    prev_conns: HashSet<u64>,
    first: bool,
    /// İlk ölçümde çalışmakta olan programlar.
    baseline: HashSet<String>,
    /// Sonradan açılanlar: küçük de olsalar kendi balıklarını alırlar.
    promoted: HashSet<String>,
    /// Windows'un süreç listesinin okunduğu arabellek; ölçümler arasında saklanır.
    #[cfg_attr(any(target_os = "macos", target_os = "linux"), allow(dead_code))]
    list_buf: Vec<u64>,
    /// Linux: süreçleri ve bağlantıların sahiplerini `/proc`'tan okuyan yardımcılar.
    #[cfg(target_os = "linux")]
    reader: super::linux::procfs::Reader,
    #[cfg(target_os = "linux")]
    sockets: super::linux::procfs::Sockets,
    #[cfg(target_os = "macos")]
    mac_cache: HashMap<u32, MacProc>,
    #[cfg(target_os = "macos")]
    mac_stats: Vec<super::macos_ffi::PaProcStat>,
    #[cfg(target_os = "macos")]
    prev_sample_t: Option<Instant>,
}

/// Her sürecin özel çalışma kümesi: (süreç numarası → bayt).
///
/// Özel çalışma kümesi, bir sürecin bellekte duran ve yalnızca kendisine ait olan sayfalarıdır;
/// Görev Yöneticisi'nin "Bellek" sütunu bunu gösterir. Çalışma kümesinin tamamı toplansaydı
/// süreçlerin ortak kullandığı sayfalar (kitaplıklar) her süreçte yeniden sayılır, çok süreçli bir
/// program olduğundan iki üç kat büyük görünürdü.
///
/// Sayı, Görev Yöneticisi'nin de kaynağı olan süreç listesinden okunur: tek çağrı bütün süreçleri
/// verir ve süreçleri tek tek açmak gerekmez, yani korumalı sistem süreçleri de eksik kalmaz.
#[cfg(windows)]
fn private_working_sets(buf: &mut Vec<u64>) -> HashMap<u32, u64> {
    #[link(name = "ntdll")]
    extern "system" {
        fn NtQuerySystemInformation(class: u32, info: *mut std::ffi::c_void, size: u32, used: *mut u32) -> i32;
    }
    /// `SystemProcessInformation`
    const PROCESS_LIST: u32 = 5;
    /// `STATUS_INFO_LENGTH_MISMATCH`
    const TOO_SMALL: i32 = 0xC000_0004_u32 as i32;

    /// Listedeki bir kaydın başı (`SYSTEM_PROCESS_INFORMATION`). Yalnızca okunan alanların adı
    /// var, aradakiler yer tutar; düzen 32 ve 64 bitte Windows'unkiyle aynıdır.
    #[repr(C)]
    struct Record {
        /// Sonraki kayda kadar bayt sayısı; son kayıtta 0.
        next: u32,
        _threads: u32,
        /// `WorkingSetPrivateSize`
        private_ws: i64,
        /// Sayfa hatası ve iş parçacığı sayaçları, döngü süresi, üç zaman damgası.
        _counters: [u64; 5],
        /// Program adı: uzunlukları ve göstericisi.
        _name: [usize; 2],
        _priority: usize,
        /// `UniqueProcessId`
        pid: usize,
    }

    let mut out = HashMap::new();
    if buf.is_empty() {
        // 1 MB: birkaç yüz süreçli bir bilgisayara yeter.
        buf.resize(1 << 17, 0);
    }
    let mut used: u32 = 0;
    let mut status = TOO_SMALL;
    for _ in 0..6 {
        status = unsafe { NtQuerySystemInformation(PROCESS_LIST, buf.as_mut_ptr() as *mut std::ffi::c_void, (buf.len() * 8) as u32, &mut used) };
        if status != TOO_SMALL {
            break;
        }
        // Yetmedi: istenen boyuta, liste bu arada büyürse diye pay eklenir.
        let want = used as usize / 8 + (1 << 14);
        let len = if want > buf.len() { want } else { buf.len() * 2 };
        buf.resize(len, 0);
    }
    if status < 0 {
        return out;
    }
    let end = (used as usize).min(buf.len() * 8);
    let base = buf.as_ptr() as *const u8;
    let mut at = 0usize;
    while at + std::mem::size_of::<Record>() <= end {
        // Kayıt arabelleğin içindedir (üstteki sınama); hizasına güvenilmeden kopyalanır.
        let rec = unsafe { std::ptr::read_unaligned(base.add(at) as *const Record) };
        out.insert(rec.pid as u32, rec.private_ws.max(0) as u64);
        if rec.next == 0 {
            break;
        }
        at += rec.next as usize;
    }
    out
}

/// Groups helper processes inside a macOS `.app` bundle (Renderer, GPU, Plugin, Electron)
/// under the parent app's name, or returns the full executable filename when outside a bundle.
#[cfg(target_os = "macos")]
fn app_bundle_name(exe: &std::path::Path) -> Option<String> {
    for comp in exe.components() {
        let s = comp.as_os_str().to_string_lossy();
        if s.len() > 4 && s[s.len() - 4..].eq_ignore_ascii_case(".app") {
            let base = &s[..s.len() - 4];
            if !base.is_empty() {
                return Some(base.to_string());
            }
        }
    }
    None
}

/// Resolves a macOS process label from the raw path/name returned by `pa_proc_label`,
/// grouping `.app` bundle helpers under the parent app name.
#[cfg(target_os = "macos")]
fn resolve_mac_name(pid: u32) -> String {
    let mut buf = [0u8; 4096];
    let n = unsafe { super::macos_ffi::pa_proc_label(pid as i32, buf.as_mut_ptr() as *mut std::ffi::c_char, buf.len() as i32) };
    if n <= 0 {
        return String::new();
    }
    let raw = String::from_utf8_lossy(&buf[..n as usize]).trim().to_string();
    if raw.is_empty() {
        return String::new();
    }
    let p = std::path::Path::new(&raw);
    if raw.starts_with('/') {
        if let Some(bundle) = app_bundle_name(p) {
            return bundle;
        }
        if let Some(file) = p.file_name().and_then(|f| f.to_str()) {
            if !file.is_empty() {
                return file.to_string();
            }
        }
    }
    raw
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn process_name(p: &sysinfo::Process) -> String {
    p.name().to_string_lossy().to_string()
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn process_memory(pid: u32, fallback: u64, private: &HashMap<u32, u64>) -> u64 {
    private.get(&pid).copied().unwrap_or(fallback)
}

/// Windows dışında bu ölçü okunmaz: çalışma kümesinin tamamı kullanılır.
#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn private_working_sets(_buf: &mut Vec<u64>) -> HashMap<u32, u64> {
    HashMap::new()
}

impl Sampler {
    pub fn new() -> Sampler {
        let mut sys = System::new();
        sys.refresh_cpu_usage();
        let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f32;
        Sampler {
            sys,
            networks: sysinfo::Networks::new(),
            network_time: None,
            #[cfg(windows)]
            gpu: super::gpu::Monitor::new(),
            geo: Geo::load(),
            cores,
            prev_conns: HashSet::new(),
            first: true,
            baseline: HashSet::new(),
            promoted: HashSet::new(),
            list_buf: Vec::new(),
            #[cfg(target_os = "macos")]
            mac_cache: HashMap::new(),
            #[cfg(target_os = "macos")]
            mac_stats: vec![super::macos_ffi::PaProcStat::default(); 2048],
            #[cfg(target_os = "macos")]
            prev_sample_t: None,
            #[cfg(target_os = "linux")]
            reader: Default::default(),
            #[cfg(target_os = "linux")]
            sockets: Default::default(),
        }
    }

    /// (süreç, ülke kodu, bağlantı kimliği)
    #[cfg(windows)]
    fn connections(&self) -> Vec<(u32, u16, u64)> {
        match &self.geo {
            Some(geo) => super::net::connections(geo).into_iter().map(|c| (c.pid, c.code, c.key)).collect(),
            None => Vec::new(),
        }
    }

    #[cfg(target_os = "macos")]
    fn connections(&self) -> Vec<(u32, u16, u64)> {
        match &self.geo {
            Some(geo) => super::net::connections(geo).into_iter().map(|c| (c.pid, c.code, c.key)).collect(),
            None => Vec::new(),
        }
    }

    #[cfg(target_os = "linux")]
    fn connections(&mut self) -> Vec<(u32, u16, u64)> {
        match &self.geo {
            Some(geo) => super::net::connections(geo, &mut self.sockets).into_iter().map(|c| (c.pid, c.code, c.key)).collect(),
            None => Vec::new(),
        }
    }

    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    fn connections(&self) -> Vec<(u32, u16, u64)> {
        Vec::new()
    }

    pub fn sample(&mut self) -> Snapshot {
        let first = self.first;
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        self.networks.refresh(true);
        let now = Instant::now();
        let traffic = self.network_time.replace(now).and_then(|last| {
            let seconds = now.duration_since(last).as_secs_f32();
            let mut rates = super::Traffic::default();
            if seconds <= 0.0 || self.networks.is_empty() {
                return None;
            }
            for (name, data) in &self.networks {
                if matches!(name.as_str(), "lo" | "lo0") || name.starts_with("Loopback Pseudo-Interface") {
                    continue;
                }
                rates.down += data.received() as f32 / seconds;
                rates.up += data.transmitted() as f32 / seconds;
            }
            Some(rates)
        });

        // Bağlantılar: süreç başına ülke sayımı ve yeni açılanlar.
        let conns = self.connections();
        let mut by_pid: HashMap<u32, Vec<(u16, bool)>> = HashMap::new();
        let mut keys = HashSet::with_capacity(conns.len());
        for (pid, code, key) in &conns {
            let fresh = !first && !self.prev_conns.contains(key);
            by_pid.entry(*pid).or_default().push((*code, fresh));
            keys.insert(*key);
        }
        let conn_count = conns.len() as u32;
        self.prev_conns = keys;
        self.first = false;

        let net_of = |pids: &[u32]| -> (u32, Vec<(u16, u32)>, Vec<u16>) {
            let mut counts: HashMap<u16, u32> = HashMap::new();
            let mut fresh = Vec::new();
            let mut total = 0;
            for pid in pids {
                if let Some(list) = by_pid.get(pid) {
                    for (code, is_new) in list {
                        *counts.entry(*code).or_default() += 1;
                        total += 1;
                        if *is_new && fresh.len() < 6 {
                            fresh.push(*code);
                        }
                    }
                }
            }
            let mut countries: Vec<(u16, u32)> = counts.into_iter().collect();
            countries.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            (total, countries, fresh)
        };

        let mut groups: HashMap<String, Group> = HashMap::new();
        let mut school: Vec<ProcEntry> = Vec::new();
        let mut proc_count = 0u32;
        let record_group = |groups: &mut HashMap<String, Group>, pid: u32, name: String, mem: u64, cpu: f32| {
            let key = stem(&name);
            let g = groups.entry(key).or_default();
            if g.procs == 0 || mem > g.top_mem {
                g.top_mem = mem;
                g.top_pid = pid;
                g.name = name;
            }
            g.mem += mem;
            g.cpu += cpu;
            g.procs += 1;
            g.pids.push(pid);
        };

        #[cfg(target_os = "macos")]
        {
            let now = Instant::now();
            let elapsed_ns = self.prev_sample_t.map(|t| now.duration_since(t).as_nanos() as u64).unwrap_or(0);
            self.prev_sample_t = Some(now);
            let mut n = unsafe { super::macos_ffi::pa_sample_procs(self.mac_stats.as_mut_ptr(), self.mac_stats.len() as i32) };
            if n as usize == self.mac_stats.len() && self.mac_stats.len() < 8192 {
                self.mac_stats.resize(self.mac_stats.len() * 2, super::macos_ffi::PaProcStat::default());
                n = unsafe { super::macos_ffi::pa_sample_procs(self.mac_stats.as_mut_ptr(), self.mac_stats.len() as i32) };
            }
            let count = n.max(0) as usize;
            let mut alive = HashSet::with_capacity(count);
            for st in &self.mac_stats[..count] {
                if st.pid == 0 {
                    continue;
                }
                alive.insert(st.pid);
                let (name, cpu) = match self.mac_cache.get_mut(&st.pid) {
                    Some(prev) if prev.start_abstime == st.start_abstime => {
                        let delta_ns = st.cpu_time_ns.saturating_sub(prev.cpu_ns);
                        prev.cpu_ns = st.cpu_time_ns;
                        let pct = if elapsed_ns > 0 { ((delta_ns as f64 / elapsed_ns as f64) * 100.0) as f32 / self.cores } else { 0.0 };
                        (prev.name.clone(), pct.clamp(0.0, 100.0))
                    }
                    _ => {
                        let resolved = resolve_mac_name(st.pid);
                        self.mac_cache.insert(st.pid, MacProc { start_abstime: st.start_abstime, cpu_ns: st.cpu_time_ns, name: resolved.clone() });
                        (resolved, 0.0)
                    }
                };
                if name.is_empty() {
                    continue;
                }
                proc_count += 1;
                record_group(&mut groups, st.pid, name, st.footprint, cpu);
            }
            self.mac_cache.retain(|pid, _| alive.contains(pid));
        }

        #[cfg(target_os = "linux")]
        for p in self.reader.sample(self.cores) {
            if p.name.is_empty() {
                continue;
            }
            proc_count += 1;
            let mem_mb = p.mem as f32 / 1048576.0;
            // Arka plan hizmetleri Windows'taki hizmet barındırıcılarının karşılığıdır: tanınmayan
            // ve küçük olanların her biri sürüde bir balıktır, kendi adıyla.
            if p.service && mem_mb < SERVICE_SOLO_MB && categorize(&stem(&p.name)) == Category::Other {
                let (conns, countries, fresh) = net_of(&[p.pid]);
                school.push(ProcEntry { key: format!("{}#{}", p.name, p.pid), name: p.name, detail: String::new(), category: Category::SystemHost, school: true, mem_mb, cpu: p.cpu, procs: 1, pid: p.pid, conns, countries, fresh });
                continue;
            }
            record_group(&mut groups, p.pid, p.name, p.mem, p.cpu);
        }

        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        {
            let kind = ProcessRefreshKind::nothing().with_cpu().with_memory().with_cmd(UpdateKind::OnlyIfNotSet);
            self.sys.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
            // Bellek ölçüsü özel çalışma kümesidir. Bu listede olmayan süreç için (iki okuma arasında
            // açılmışsa) çalışma kümesinin tamamı alınır.
            let private = private_working_sets(&mut self.list_buf);
            for (pid, p) in self.sys.processes() {
                let pid = pid.as_u32();
                let name = process_name(p);
                // 0 numaralı süreç "boşta" sayacıdır, gerçek bir program değildir.
                if pid == 0 || name.is_empty() {
                    continue;
                }
                proc_count += 1;
                let mem = process_memory(pid, p.memory(), &private);
                let cpu = p.cpu_usage() / self.cores;
                if stem(&name) == "svchost" {
                    let (conns, countries, fresh) = net_of(&[pid]);
                    school.push(ProcEntry {
                        key: format!("svchost.exe#{pid}"),
                        name,
                        detail: service_from_cmd(p.cmd()),
                        category: Category::SystemHost,
                        school: true,
                        mem_mb: mem as f32 / 1048576.0,
                        cpu,
                        procs: 1,
                        pid,
                        conns,
                        countries,
                        fresh,
                    });
                    continue;
                }
                record_group(&mut groups, pid, name, mem, cpu);
            }
        }

        // Okunaklı adlar her ölçümde geçerli dile göre seçilir: dil değişince adlar da değişir.
        let lang = crate::lang::current();
        #[cfg(windows)]
        let mut gpu = self.gpu.as_mut().and_then(|m| m.sample());
        #[cfg(windows)]
        if let Some(data) = &mut gpu {
            for e in &school {
                data.program(e, &[e.pid]);
            }
        }
        let mut solo: Vec<ProcEntry> = groups
            .into_iter()
            .map(|(key, g)| {
                let (conns, countries, fresh) = net_of(&g.pids);
                let detail = friendly(&key).map(|n| n.get(lang)).unwrap_or("").to_string();
                let entry = ProcEntry { category: categorize(&key), key, name: g.name, detail, school: false, mem_mb: g.mem as f32 / 1048576.0, cpu: g.cpu, procs: g.procs, pid: g.top_pid, conns, countries, fresh };
                #[cfg(windows)]
                if let Some(data) = &mut gpu {
                    data.program(&entry, &g.pids);
                }
                entry
            })
            .collect();
        // İlk ölçümden sonra açılan programlar küçük de olsalar kendi balıklarını alır:
        // "yeni program = içeri giren yeni balık" böylece her zaman görünür.
        if first {
            self.baseline = solo.iter().map(|e| e.key.clone()).collect();
        } else {
            for e in &solo {
                if !self.baseline.contains(&e.key) && self.promoted.len() < 24 {
                    self.promoted.insert(e.key.clone());
                }
            }
            let alive: HashSet<&str> = solo.iter().map(|e| e.key.as_str()).collect();
            self.promoted.retain(|k| alive.contains(k.as_str()));
            self.baseline.retain(|k| alive.contains(k.as_str()));
        }

        // En çok bellek kullananlar tek başına yüzer; küçükler sürüye katılır.
        solo.sort_by(|a, b| b.mem_mb.total_cmp(&a.mem_mb).then_with(|| a.key.cmp(&b.key)));
        let mut keep: Vec<ProcEntry> = Vec::with_capacity(MAX_SOLO);
        for mut e in solo {
            let big = keep.len() < MAX_SOLO && (e.mem_mb >= SOLO_MIN_MB || e.conns > 0 || e.category != Category::Other);
            if big || self.promoted.contains(&e.key) {
                keep.push(e);
            } else {
                e.school = true;
                school.push(e);
            }
        }
        let mut solo = keep;
        school.sort_by(|a, b| (b.conns > 0).cmp(&(a.conns > 0)).then(b.mem_mb.total_cmp(&a.mem_mb)).then_with(|| a.key.cmp(&b.key)));
        school.truncate(MAX_SCHOOL);
        solo.extend(school);

        Snapshot {
            entries: solo,
            traffic,
            #[cfg(windows)]
            gpu: gpu.map(|data| data.finish()),
            #[cfg(not(windows))]
            gpu: None,
            cpu_total: self.sys.global_cpu_usage(),
            mem_used_gb: self.sys.used_memory() as f32 / 1073741824.0,
            mem_total_gb: self.sys.total_memory() as f32 / 1073741824.0,
            proc_count,
            conn_count,
        }
    }
}

/// Arka planda örnekleyip her görüntüyü kanala yollar. `wake` yeni veri geldiğinde çağrılır.
pub fn spawn(tx: Sender<Snapshot>, stop: Arc<AtomicBool>, interval: Duration, wake: Box<dyn Fn() + Send>) -> std::thread::JoinHandle<()> {
    std::thread::Builder::new()
        .name("ornekleyici".into())
        .spawn(move || {
            let mut sampler = Sampler::new();
            // İşlemci kullanımı iki ölçüm arasındaki farktan hesaplanır: ilk ölçüm sıfır verir.
            sampler.sample();
            std::thread::sleep(Duration::from_millis(450));
            while !stop.load(Ordering::Relaxed) {
                if tx.send(sampler.sample()).is_err() {
                    break;
                }
                wake();
                let mut left = interval;
                while left > Duration::ZERO && !stop.load(Ordering::Relaxed) {
                    let step = left.min(Duration::from_millis(100));
                    std::thread::sleep(step);
                    left -= step;
                }
            }
        })
        .expect("örnekleyici başlatılamadı")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn well_known_programs_get_their_family() {
        assert_eq!(categorize(&stem("chrome.exe")), Category::Browser);
        assert_eq!(categorize(&stem("MsMpEng.exe")), Category::Security);
        assert_eq!(categorize(&stem("svchost.exe")), Category::SystemHost);
        assert_eq!(categorize(&stem("Code.exe")), Category::Dev);
        assert_eq!(categorize(&stem("bilinmeyen.exe")), Category::Other);
        assert_eq!(categorize("safari"), Category::Browser);
        assert_eq!(categorize("windowserver"), Category::Graphics);
        assert_eq!(categorize("finder"), Category::Core);
        assert_eq!(categorize("messages"), Category::Chat);
        // Linux'ta adlar uzantısızdır; büyük harfliler küçültülerek aranır.
        assert_eq!(categorize(&stem("firefox-esr")), Category::Browser);
        assert_eq!(categorize(&stem("Xorg")), Category::Graphics);
        assert_eq!(categorize(&stem("gnome-shell")), Category::Graphics);
        assert_eq!(categorize(&stem("systemd")), Category::Core);
        assert_eq!(categorize(&stem("nautilus")), Category::Core);
        assert_eq!(categorize(&stem("soffice.bin")), Category::Office);
        assert_eq!(categorize(&stem("pipewire")), Category::Media);
        assert_eq!(categorize(&stem("telegram-desktop")), Category::Chat);
        assert_eq!(categorize(&stem("clamd")), Category::Security);
        // Arka plan hizmetleri tabloda yer almaz: tanınmadıkları için sürüye katılırlar.
        assert_eq!(categorize(&stem("NetworkManager")), Category::Other);
        assert_eq!(categorize(&stem("systemd-journald")), Category::Other);
        assert_eq!(friendly("gnome-shell").map(|n| n.get(Lang::En)), Some("GNOME Shell"));
        assert_eq!(friendly("soffice.bin").map(|n| n.get(Lang::Tr)), Some("LibreOffice"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_helpers_group_under_their_app_bundle() {
        let p = std::path::Path::new("/Applications/Google Chrome.app/Contents/Frameworks/Google Chrome Framework.framework/Versions/1/Helpers/Google Chrome Helper (Renderer).app/Contents/MacOS/Google Chrome Helper (Renderer)");
        assert_eq!(app_bundle_name(p).as_deref(), Some("Google Chrome"));
        let p2 = std::path::Path::new("/Applications/WhatsApp.localized/WhatsApp.app/Contents/PlugIns/Intents.appex/Contents/MacOS/Intents");
        assert_eq!(app_bundle_name(p2).as_deref(), Some("WhatsApp"));
        assert_eq!(app_bundle_name(std::path::Path::new("/usr/local/bin/node")), None);
    }

    #[test]
    fn service_name_comes_from_command_line() {
        let cmd = |s: &str| s.split(' ').map(OsString::from).collect::<Vec<_>>();
        assert_eq!(service_from_cmd(&cmd("C:\\Windows\\system32\\svchost.exe -k netsvcs -p -s Schedule")), "Schedule");
        assert_eq!(service_from_cmd(&cmd("C:\\Windows\\system32\\svchost.exe -k DcomLaunch -p")), "DcomLaunch");
        assert_eq!(service_from_cmd(&[]), "");
    }

    #[test]
    #[cfg(windows)]
    #[ignore = "requires Windows GPU performance counters and a network adapter"]
    fn live_gpu_and_network() {
        let mut sampler = Sampler::new();
        assert!(sampler.sample().traffic.is_none());
        std::thread::sleep(Duration::from_secs(1));
        let snapshot = sampler.sample();
        let net = snapshot.traffic.unwrap();
        let gpu = snapshot.gpu.unwrap();
        println!("{} GPU {:?}% VRAM {:?}/{} MB, {} programs, network {net:?}", gpu.name, gpu.load, gpu.used_mb, gpu.total_mb, gpu.programs.len());
        assert!((0.0..=100.0).contains(&gpu.load.unwrap()));
        assert!((0.0..=1.0).contains(&gpu.fill().unwrap()));
        assert!(net.down >= 0.0 && net.up >= 0.0);
    }

    #[test]
    fn sampler_sees_this_process() {
        let mut s = Sampler::new();
        let snap = s.sample();
        assert!(snap.proc_count > 3);
        assert!(snap.mem_total_gb > 0.5);
        assert!(!snap.entries.is_empty());
        // Anahtarlar tekrarsız olmalı: balıklar bunlarla eşleştirilir.
        let mut keys: Vec<&str> = snap.entries.iter().map(|e| e.key.as_str()).collect();
        keys.sort();
        let n = keys.len();
        keys.dedup();
        assert_eq!(n, keys.len());
    }

    /// Süreç listesinden okunan özel çalışma kümesi, Windows'un belgelenmiş sayacının bu süreç için
    /// verdiği sayıyla aynı olmalı.
    #[cfg(windows)]
    #[test]
    fn private_memory_matches_the_documented_counter() {
        /// `PROCESS_MEMORY_COUNTERS_EX2`
        #[repr(C)]
        struct Counters {
            cb: u32,
            _page_faults: u32,
            /// Çalışma kümesinin en yüksek değerinden özel belleğe dokuz sayaç.
            _sizes: [usize; 9],
            private_working_set: usize,
            _shared_commit: u64,
        }
        // Aynı işlev `sys` içinde sayaçların kısa biçimiyle tanımlıdır; burada uzun biçimi gerektiği
        // için öteki kitaplıktaki adıyla çağrılır.
        #[link(name = "psapi")]
        extern "system" {
            fn GetProcessMemoryInfo(process: *mut std::ffi::c_void, counters: *mut Counters, size: u32) -> i32;
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GetCurrentProcess() -> *mut std::ffi::c_void;
        }
        // Eski Windows sürümleri bu sayacı vermez: `None`.
        let documented = || {
            let mut c: Counters = unsafe { std::mem::zeroed() };
            c.cb = std::mem::size_of::<Counters>() as u32;
            (unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) } != 0).then_some(c.private_working_set as f64)
        };
        // İlk çağrı arabelleği ayırır; karşılaştırılan ikincisidir, yoksa sayıyı arabelleğin kendisi oynatır.
        let mut buf = Vec::new();
        private_working_sets(&mut buf);
        let before = documented();
        let sets = private_working_sets(&mut buf);
        let after = documented();
        assert!(sets.len() > 3, "süreç listesi okunamadı");
        let ours = *sets.get(&std::process::id()).expect("bu süreç listede yok") as f64;
        assert!(ours > 0.0);
        if let (Some(a), Some(b)) = (before, after) {
            // Öteki sınamalar aynı anda bellek ayırır: sayı iki okumanın arasında bir yerdedir.
            let slack = a.max(b) * 0.1 + 262144.0;
            assert!(ours >= a.min(b) - slack && ours <= a.max(b) + slack, "listeden {ours} bayt okundu; sayaç önce {a}, sonra {b} dedi");
        }
    }
}
