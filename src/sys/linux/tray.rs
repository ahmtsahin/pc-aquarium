//! Sistem tepsisi simgesi ve menüsü (StatusNotifierItem ve D-Bus menüsü).
//!
//! Linux masaüstlerinde tepsi simgesi bir pencere değil, D-Bus üstünde yayımlanan bir nesnedir:
//! simgeyi ve menüsünü masaüstünün kendisi (KDE Plasma, GNOME'un AppIndicator eklentisi, Xfce,
//! Cinnamon, Waybar…) çizer, tıklamaları da D-Bus çağrısı olarak geri bildirir. Simge kendi iş
//! parçacığında çalışır.
//!
//! Tepsi olmayan masaüstlerinde (eklentisiz GNOME) simge görünmez; `Tray::hosted` bunu bildirir
//! ve duvar kâğıdı modunda denetim klavyeye bırakılır.

use super::dbus::{self, Bus, Message, Writer};
use crate::lang::{self, Lang, Msg};
use crate::sys::screens::{self, Choice, Screen};
use crate::sys::tray::{command_for, TrayCmd, F_AUTOSTART, F_DEMO, F_LANG_SHIFT, F_PANEL, F_SCREEN_SHIFT, F_WALLPAPER, LANG_ID, SCREEN_ID};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";
const ITEM: &str = "org.kde.StatusNotifierItem";
const ITEM_PATH: &str = "/StatusNotifierItem";
const MENU: &str = "com.canonical.dbusmenu";
const MENU_PATH: &str = "/MenuBar";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

/// Alt menü başlıklarının numaraları (komut numaralarıyla çakışmaz).
const SCREEN_MENU: i32 = 50;
const LANG_MENU: i32 = 60;
/// Ayırıcı çizgilerin numaraları bundan sonra başlar.
const SEPARATOR: i32 = 900;

/// Menüdeki bir öğe.
#[derive(Clone, Debug, PartialEq)]
struct Item {
    id: i32,
    label: String,
    separator: bool,
    /// Onay kutusu ya da seçenek düğmesi ise işaretli mi?
    check: Option<bool>,
    radio: bool,
    children: Vec<Item>,
}

impl Item {
    fn new(id: i32, label: &str) -> Item {
        Item { id, label: label.to_string(), separator: false, check: None, radio: false, children: Vec::new() }
    }

    fn checked(id: i32, label: &str, on: bool) -> Item {
        Item { check: Some(on), ..Item::new(id, label) }
    }

    fn radio(id: i32, label: &str, on: bool) -> Item {
        Item { check: Some(on), radio: true, ..Item::new(id, label) }
    }

    fn separator(id: i32) -> Item {
        Item { separator: true, ..Item::new(id, "") }
    }

    fn find(&self, id: i32) -> Option<&Item> {
        if self.id == id {
            return Some(self);
        }
        self.children.iter().find_map(|c| c.find(id))
    }

    fn each<'a>(&'a self, out: &mut Vec<&'a Item>) {
        out.push(self);
        for c in &self.children {
            c.each(out);
        }
    }
}

/// Menüyü verilen dilde ve durumda kurar (Windows'taki menüyle aynı öğeler, aynı sıra). Ekran
/// alt menüsü yalnızca birden çok ekran varken eklenir. Kök öğenin numarası 0'dır.
fn build_menu(flags: u32, lang: Lang, screens: &[Screen]) -> Item {
    let t = |m: Msg| lang::in_lang(m, lang);
    let on = |bit: u32| flags & bit != 0;
    let mut root = Item::new(0, "");
    root.children.push(Item::checked(1, t(Msg::MenuWallpaper), on(F_WALLPAPER)));
    root.children.push(Item::new(2, t(Msg::MenuFullscreen)));
    let count = screens.len() as u32;
    if count >= 2 {
        let chosen = match Choice::from_code((flags >> F_SCREEN_SHIFT) as u8).effective(screens.len()) {
            Choice::One(n) => n as u32,
            Choice::All => count + 1,
        };
        let mut sub = Item::new(SCREEN_MENU, t(Msg::MenuScreen));
        for i in 0..count {
            sub.children.push(Item::radio((SCREEN_ID + 1 + i) as i32, &screens::describe(screens, i as usize, lang), chosen == i + 1));
        }
        sub.children.push(Item::radio((SCREEN_ID + 1 + count) as i32, t(Msg::MenuAllScreens), chosen == count + 1));
        root.children.push(sub);
    }
    root.children.push(Item::separator(SEPARATOR));
    root.children.push(Item::checked(4, t(Msg::MenuPanel), on(F_PANEL)));
    root.children.push(Item::new(3, t(Msg::MenuLabels)));
    root.children.push(Item::new(5, t(Msg::MenuTime)));
    root.children.push(Item::checked(6, t(Msg::MenuDemo), on(F_DEMO)));
    root.children.push(Item::new(7, t(Msg::MenuScreenshot)));
    root.children.push(Item::separator(SEPARATOR + 1));
    // Dil alt menüsü: her dil kendi adıyla yazılır. Başlıkta "Language" sözcüğü de durur ki
    // tanımadığı bir dile geçmiş biri menüyü yine bulabilsin.
    let title = if lang == Lang::En { "Language".to_string() } else { format!("{} / Language", t(Msg::MenuLanguage)) };
    let chosen = ((flags >> F_LANG_SHIFT) & 0xF).min(lang::COUNT as u32);
    let mut langs = Item::new(LANG_MENU, &title);
    langs.children.push(Item::radio(LANG_ID as i32, t(Msg::MenuLanguageAuto), chosen == 0));
    for l in lang::ALL {
        langs.children.push(Item::radio((LANG_ID + 1) as i32 + l.index() as i32, l.native_name(), chosen == l.index() as u32 + 1));
    }
    root.children.push(langs);
    root.children.push(Item::separator(SEPARATOR + 2));
    root.children.push(Item::checked(8, t(Msg::MenuAutostart), on(F_AUTOSTART)));
    root.children.push(Item::new(9, t(Msg::MenuQuit)));
    root
}

/// Bir öğenin özellikleri: `a{sv}`.
fn write_properties(w: &mut Writer, item: &Item) {
    w.array(8, |w| {
        let text = |w: &mut Writer, key: &str, value: &str| {
            w.record(|w| {
                w.string(key);
                w.variant("s", |w| w.string(value));
            })
        };
        if item.separator {
            text(w, "type", "separator");
            return;
        }
        if item.id != 0 {
            // Alt çizgi, menülerde kısayol harfini işaretler: yazının içindeki çizgiler ikilenir.
            text(w, "label", &item.label.replace('_', "__"));
        }
        if !item.children.is_empty() {
            text(w, "children-display", "submenu");
        }
        if let Some(on) = item.check {
            text(w, "toggle-type", if item.radio { "radio" } else { "checkmark" });
            w.record(|w| {
                w.string("toggle-state");
                w.variant("i", |w| w.i32(on as i32));
            });
        }
    });
}

/// Bir öğe ve (derinlik yettiğince) altındakiler: `(ia{sv}av)`. Derinlik −1 ise hepsi.
fn write_node(w: &mut Writer, item: &Item, depth: i32) {
    w.record(|w| {
        w.i32(item.id);
        write_properties(w, item);
        w.array(1, |w| {
            if depth != 0 {
                for child in &item.children {
                    w.variant("(ia{sv}av)", |w| write_node(w, child, depth - 1));
                }
            }
        });
    });
}

/// Simgenin görüntüleri: `a(iiay)`. Her biri genişlik, yükseklik ve satır satır ARGB baytlarıdır.
fn write_icons(w: &mut Writer) {
    w.array(8, |w| {
        for size in [22u32, 32, 48, 64] {
            let rgba = crate::sys::icon_rgba(size);
            w.record(|w| {
                w.i32(size as i32);
                w.i32(size as i32);
                w.array(1, |w| {
                    for p in rgba.chunks_exact(4) {
                        w.buf.extend_from_slice(&[p[3], p[0], p[1], p[2]]);
                    }
                });
            });
        }
    });
}

/// Simgenin bir özelliğini değişken türlü değer olarak yazar; bilinmeyen özellikte `false`.
fn write_item_property(w: &mut Writer, name: &str) -> bool {
    match name {
        "Category" => w.variant("s", |w| w.string("ApplicationStatus")),
        "Id" => w.variant("s", |w| w.string("pc-aquarium")),
        "Title" => w.variant("s", |w| w.string("PC Aquarium")),
        "Status" => w.variant("s", |w| w.string("Active")),
        "IconName" | "IconThemePath" | "OverlayIconName" | "AttentionIconName" | "AttentionMovieName" => w.variant("s", |w| w.string("")),
        "WindowId" => w.variant("i", |w| w.i32(0)),
        // Sol tık da menüyü açsın.
        "ItemIsMenu" => w.variant("b", |w| w.boolean(true)),
        "Menu" => w.variant("o", |w| w.string(MENU_PATH)),
        "IconPixmap" => w.variant("a(iiay)", write_icons),
        "OverlayIconPixmap" | "AttentionIconPixmap" => w.variant("a(iiay)", |w| w.array(8, |_| {})),
        // İpucu yalnızca uygulamanın adıdır: dil değişse de doğru kalır.
        "ToolTip" => w.variant("(sa(iiay)ss)", |w| {
            w.record(|w| {
                w.string("");
                w.array(8, |_| {});
                w.string("PC Aquarium");
                w.string("");
            })
        }),
        _ => return false,
    }
    true
}

const ITEM_PROPERTIES: [&str; 16] = [
    "Category",
    "Id",
    "Title",
    "Status",
    "WindowId",
    "IconName",
    "IconThemePath",
    "IconPixmap",
    "OverlayIconName",
    "OverlayIconPixmap",
    "AttentionIconName",
    "AttentionIconPixmap",
    "AttentionMovieName",
    "ToolTip",
    "ItemIsMenu",
    "Menu",
];

fn write_menu_property(w: &mut Writer, name: &str) -> bool {
    match name {
        "Version" => w.variant("u", |w| w.u32(3)),
        "TextDirection" => w.variant("s", |w| w.string("ltr")),
        "Status" => w.variant("s", |w| w.string("normal")),
        "IconThemePath" => w.variant("as", |w| w.array(4, |_| {})),
        _ => return false,
    }
    true
}

const MENU_PROPERTIES: [&str; 4] = ["Version", "TextDirection", "Status", "IconThemePath"];

const INTROSPECT_ITEM: &str = r#"<!DOCTYPE node PUBLIC "-//freedesktop//DTD D-BUS Object Introspection 1.0//EN" "http://www.freedesktop.org/standards/dbus/1.0/introspect.dtd">
<node>
 <interface name="org.kde.StatusNotifierItem">
  <property name="Category" type="s" access="read"/>
  <property name="Id" type="s" access="read"/>
  <property name="Title" type="s" access="read"/>
  <property name="Status" type="s" access="read"/>
  <property name="WindowId" type="i" access="read"/>
  <property name="IconName" type="s" access="read"/>
  <property name="IconThemePath" type="s" access="read"/>
  <property name="IconPixmap" type="a(iiay)" access="read"/>
  <property name="OverlayIconName" type="s" access="read"/>
  <property name="OverlayIconPixmap" type="a(iiay)" access="read"/>
  <property name="AttentionIconName" type="s" access="read"/>
  <property name="AttentionIconPixmap" type="a(iiay)" access="read"/>
  <property name="AttentionMovieName" type="s" access="read"/>
  <property name="ToolTip" type="(sa(iiay)ss)" access="read"/>
  <property name="ItemIsMenu" type="b" access="read"/>
  <property name="Menu" type="o" access="read"/>
  <method name="ContextMenu"><arg name="x" type="i" direction="in"/><arg name="y" type="i" direction="in"/></method>
  <method name="Activate"><arg name="x" type="i" direction="in"/><arg name="y" type="i" direction="in"/></method>
  <method name="SecondaryActivate"><arg name="x" type="i" direction="in"/><arg name="y" type="i" direction="in"/></method>
  <method name="Scroll"><arg name="delta" type="i" direction="in"/><arg name="orientation" type="s" direction="in"/></method>
  <signal name="NewTitle"/>
  <signal name="NewIcon"/>
  <signal name="NewToolTip"/>
  <signal name="NewStatus"><arg name="status" type="s"/></signal>
 </interface>
 <interface name="org.freedesktop.DBus.Properties">
  <method name="Get"><arg name="interface" type="s" direction="in"/><arg name="name" type="s" direction="in"/><arg name="value" type="v" direction="out"/></method>
  <method name="GetAll"><arg name="interface" type="s" direction="in"/><arg name="values" type="a{sv}" direction="out"/></method>
 </interface>
 <interface name="org.freedesktop.DBus.Introspectable">
  <method name="Introspect"><arg name="xml" type="s" direction="out"/></method>
 </interface>
</node>
"#;

const INTROSPECT_MENU: &str = r#"<!DOCTYPE node PUBLIC "-//freedesktop//DTD D-BUS Object Introspection 1.0//EN" "http://www.freedesktop.org/standards/dbus/1.0/introspect.dtd">
<node>
 <interface name="com.canonical.dbusmenu">
  <property name="Version" type="u" access="read"/>
  <property name="TextDirection" type="s" access="read"/>
  <property name="Status" type="s" access="read"/>
  <property name="IconThemePath" type="as" access="read"/>
  <method name="GetLayout"><arg name="parentId" type="i" direction="in"/><arg name="recursionDepth" type="i" direction="in"/><arg name="propertyNames" type="as" direction="in"/><arg name="revision" type="u" direction="out"/><arg name="layout" type="(ia{sv}av)" direction="out"/></method>
  <method name="GetGroupProperties"><arg name="ids" type="ai" direction="in"/><arg name="propertyNames" type="as" direction="in"/><arg name="properties" type="a(ia{sv})" direction="out"/></method>
  <method name="GetProperty"><arg name="id" type="i" direction="in"/><arg name="name" type="s" direction="in"/><arg name="value" type="v" direction="out"/></method>
  <method name="Event"><arg name="id" type="i" direction="in"/><arg name="eventId" type="s" direction="in"/><arg name="data" type="v" direction="in"/><arg name="timestamp" type="u" direction="in"/></method>
  <method name="EventGroup"><arg name="events" type="a(isvu)" direction="in"/><arg name="idErrors" type="ai" direction="out"/></method>
  <method name="AboutToShow"><arg name="id" type="i" direction="in"/><arg name="needUpdate" type="b" direction="out"/></method>
  <method name="AboutToShowGroup"><arg name="ids" type="ai" direction="in"/><arg name="updatesNeeded" type="ai" direction="out"/><arg name="idErrors" type="ai" direction="out"/></method>
  <signal name="ItemsPropertiesUpdated"><arg name="updatedProps" type="a(ia{sv})"/><arg name="removedProps" type="a(ias)"/></signal>
  <signal name="LayoutUpdated"><arg name="revision" type="u"/><arg name="parent" type="i"/></signal>
  <signal name="ItemActivationRequested"><arg name="id" type="i"/><arg name="timestamp" type="u"/></signal>
 </interface>
 <interface name="org.freedesktop.DBus.Properties">
  <method name="Get"><arg name="interface" type="s" direction="in"/><arg name="name" type="s" direction="in"/><arg name="value" type="v" direction="out"/></method>
  <method name="GetAll"><arg name="interface" type="s" direction="in"/><arg name="values" type="a{sv}" direction="out"/></method>
 </interface>
 <interface name="org.freedesktop.DBus.Introspectable">
  <method name="Introspect"><arg name="xml" type="s" direction="out"/></method>
 </interface>
</node>
"#;

const INTROSPECT_ROOT: &str = "<node><node name=\"StatusNotifierItem\"/><node name=\"MenuBar\"/></node>";

struct State {
    send: Box<dyn Fn(TrayCmd) + Send>,
    flags: Arc<AtomicU32>,
    hosted: Arc<AtomicBool>,
    /// Veri yolundaki adımız: tepsiye bununla kaydolunur.
    name: String,
    menu: Item,
    /// Menünün sürüm numarası: içerik her değiştiğinde artar.
    revision: u32,
    /// Menünün son kurulduğu durum.
    built: (u32, Lang, Vec<Screen>),
    /// Simgenin durumu bir kez olsun yazıldı mı?
    announced: bool,
}

impl State {
    /// Menü, o anki duruma (onay işaretleri, dil, ekranlar) göre yeniden kurulur. Değiştiyse
    /// gösterenlere haber verilir ve `true` döner. Ekranlar yalnızca `screens` verilince yenilenir.
    fn refresh(&mut self, bus: &mut Bus, screens: Option<Vec<Screen>>) -> bool {
        let now = (self.flags.load(Ordering::Relaxed), lang::current(), screens.unwrap_or_else(|| self.built.2.clone()));
        if now == self.built {
            return false;
        }
        self.menu = build_menu(now.0, now.1, &now.2);
        self.built = now;
        self.revision += 1;
        let mut w = Writer::new();
        w.u32(self.revision);
        w.i32(0);
        let _ = bus.emit(MENU_PATH, MENU, "LayoutUpdated", "ui", w.buf);
        true
    }

    /// Menüden bir öğe seçildi.
    fn clicked(&self, id: i32) {
        if let Some(cmd) = command_for(id, self.built.2.len() as u32) {
            (self.send)(cmd);
        }
    }

    /// Tepsiye kaydolur.
    fn register(&mut self, bus: &mut Bus) {
        let mut w = Writer::new();
        w.string(&self.name);
        let registered = bus.call(WATCHER, WATCHER_PATH, WATCHER, "RegisterStatusNotifierItem", "s", w.buf).is_ok();
        self.check_host(bus, registered);
    }

    /// Simgeyi gösteren biri var mı? Kayıt tutan hizmet, gösteren olmadan da çalışıyor olabilir.
    fn check_host(&mut self, bus: &mut Bus, registered: bool) {
        let hosted = registered && {
            let mut w = Writer::new();
            w.string(WATCHER);
            w.string("IsStatusNotifierHostRegistered");
            // Yanıt, değişken türlü bir doğru/yanlış değeridir.
            let answer = bus.call(WATCHER, WATCHER_PATH, PROPERTIES, "Get", "ss", w.buf).ok().and_then(|m| {
                let mut r = m.reader();
                if r.signature()? == "b" {
                    r.u32()
                } else {
                    None
                }
            });
            answer == Some(1)
        };
        let was = self.hosted.swap(hosted, Ordering::Relaxed);
        if hosted != was || !self.announced {
            self.announced = true;
            note!("sistem tepsisi simgesi: {}", "tray icon: {}", if hosted { crate::sys::tr("eklendi", "added") } else { crate::sys::tr("bu masaüstünde simgeyi gösterecek bir tepsi yok", "this desktop has no tray to show it") });
        }
    }

    fn properties(&self, bus: &mut Bus, m: &Message) -> Result<(), String> {
        let mut r = m.reader();
        let interface = r.string().unwrap_or("");
        let (names, write): (&[&str], fn(&mut Writer, &str) -> bool) = match (m.path.as_str(), interface) {
            (ITEM_PATH, ITEM) => (&ITEM_PROPERTIES, write_item_property),
            (MENU_PATH, MENU) => (&MENU_PROPERTIES, write_menu_property),
            _ => return bus.fail(m, "org.freedesktop.DBus.Error.UnknownInterface", interface),
        };
        let mut w = Writer::new();
        match m.member.as_str() {
            "Get" => {
                let name = r.string().unwrap_or("");
                if !write(&mut w, name) {
                    return bus.fail(m, "org.freedesktop.DBus.Error.UnknownProperty", name);
                }
                bus.reply(m, "v", w.buf)
            }
            "GetAll" => {
                w.array(8, |w| {
                    for name in names {
                        w.record(|w| {
                            w.string(name);
                            write(w, name);
                        });
                    }
                });
                bus.reply(m, "a{sv}", w.buf)
            }
            _ => bus.fail(m, "org.freedesktop.DBus.Error.UnknownMethod", &m.member),
        }
    }

    fn menu_call(&mut self, bus: &mut Bus, m: &Message) -> Result<(), String> {
        let mut r = m.reader();
        let mut w = Writer::new();
        match m.member.as_str() {
            "GetLayout" => {
                let (parent, depth) = (r.i32().unwrap_or(0), r.i32().unwrap_or(-1));
                let Some(item) = self.menu.find(parent) else { return bus.fail(m, "org.freedesktop.DBus.Error.InvalidArgs", "no such menu item") };
                w.u32(self.revision);
                write_node(&mut w, item, depth);
                bus.reply(m, "u(ia{sv}av)", w.buf)
            }
            "GetGroupProperties" => {
                let mut wanted = Vec::new();
                if let Some(end) = r.array(4) {
                    while r.at < end {
                        let Some(id) = r.i32() else { break };
                        wanted.push(id);
                    }
                }
                let mut all = Vec::new();
                self.menu.each(&mut all);
                w.array(8, |w| {
                    for item in all.into_iter().filter(|i| wanted.is_empty() || wanted.contains(&i.id)) {
                        w.record(|w| {
                            w.i32(item.id);
                            write_properties(w, item);
                        });
                    }
                });
                bus.reply(m, "a(ia{sv})", w.buf)
            }
            "GetProperty" => {
                let (id, name) = (r.i32().unwrap_or(-1), r.string().unwrap_or(""));
                let Some(item) = self.menu.find(id) else { return bus.fail(m, "org.freedesktop.DBus.Error.InvalidArgs", "no such menu item") };
                match (name, item.check) {
                    ("label", _) => w.variant("s", |w| w.string(&item.label.replace('_', "__"))),
                    ("toggle-state", Some(on)) => w.variant("i", |w| w.i32(on as i32)),
                    ("enabled" | "visible", _) => w.variant("b", |w| w.boolean(true)),
                    _ => return bus.fail(m, "org.freedesktop.DBus.Error.InvalidArgs", "no such property"),
                }
                bus.reply(m, "v", w.buf)
            }
            "Event" => {
                let (id, event) = (r.i32().unwrap_or(-1), r.string().unwrap_or(""));
                // Önce yanıt: komut uygulamayı kapatıyorsa çağıran yanıtsız kalmasın.
                let result = bus.reply(m, "", Vec::new());
                if event == "clicked" {
                    self.clicked(id);
                }
                result
            }
            "EventGroup" => {
                let mut clicks = Vec::new();
                if let Some(end) = r.array(8) {
                    while r.at < end {
                        r.pad(8);
                        let (Some(id), Some(event)) = (r.i32(), r.string()) else { break };
                        if r.skip("vu").is_none() {
                            break;
                        }
                        if event == "clicked" {
                            clicks.push(id);
                        }
                    }
                }
                w.array(4, |_| {});
                let result = bus.reply(m, "ai", w.buf);
                for id in clicks {
                    self.clicked(id);
                }
                result
            }
            "AboutToShow" => {
                // Menü açılmak üzere: bağlı ekranlar da yeniden okunur.
                let changed = self.refresh(bus, Some(screens::list()));
                w.boolean(changed);
                bus.reply(m, "b", w.buf)
            }
            "AboutToShowGroup" => {
                let changed = self.refresh(bus, Some(screens::list()));
                w.array(4, |w| {
                    if changed {
                        w.i32(0);
                    }
                });
                w.array(4, |_| {});
                bus.reply(m, "aiai", w.buf)
            }
            _ => bus.fail(m, "org.freedesktop.DBus.Error.UnknownMethod", &m.member),
        }
    }

    fn handle(&mut self, bus: &mut Bus, m: &Message) -> Result<(), String> {
        if m.kind == dbus::SIGNAL {
            match (m.interface.as_str(), m.member.as_str()) {
                // Tepsi (yeniden) başladı: simge yeniden kaydedilir.
                (dbus::BUS, "NameOwnerChanged") => {
                    let mut r = m.reader();
                    if let (Some(WATCHER), Some(_), Some(owner)) = (r.string(), r.string(), r.string()) {
                        if owner.is_empty() {
                            self.hosted.store(false, Ordering::Relaxed);
                        } else {
                            self.register(bus);
                        }
                    }
                }
                (WATCHER, "StatusNotifierHostRegistered" | "StatusNotifierHostUnregistered") => self.check_host(bus, true),
                _ => {}
            }
            return Ok(());
        }
        if m.kind != dbus::CALL {
            return Ok(());
        }
        match (m.path.as_str(), m.interface.as_str(), m.member.as_str()) {
            (_, PROPERTIES, _) => self.properties(bus, m),
            (path, "org.freedesktop.DBus.Introspectable", "Introspect") => {
                let mut w = Writer::new();
                w.string(match path {
                    ITEM_PATH => INTROSPECT_ITEM,
                    MENU_PATH => INTROSPECT_MENU,
                    _ => INTROSPECT_ROOT,
                });
                bus.reply(m, "s", w.buf)
            }
            (_, "org.freedesktop.DBus.Peer", "Ping") => bus.reply(m, "", Vec::new()),
            // Menüyü tepsi kendisi açar; bunlar yalnızca "tıklandı" bildirimleridir.
            (ITEM_PATH, ITEM, "Activate" | "SecondaryActivate" | "ContextMenu" | "Scroll") => bus.reply(m, "", Vec::new()),
            (MENU_PATH, MENU, _) => self.menu_call(bus, m),
            _ => bus.fail(m, "org.freedesktop.DBus.Error.UnknownMethod", &m.member),
        }
    }
}

fn run(mut bus: Bus, mut state: State, quit: Arc<AtomicBool>) {
    let text = |s: &str| {
        let mut w = Writer::new();
        w.string(s);
        w.buf
    };
    // Tepsinin veri yoluna girip çıkması ve simgeyi gösterenlerin değişmesi izlenir.
    for rule in [format!("type='signal',sender='{}',interface='{}',member='NameOwnerChanged',arg0='{WATCHER}'", dbus::BUS, dbus::BUS), format!("type='signal',interface='{WATCHER}'")] {
        let _ = bus.call(dbus::BUS, dbus::BUS_PATH, dbus::BUS, "AddMatch", "s", text(&rule));
    }
    state.register(&mut bus);
    while !quit.load(Ordering::Relaxed) {
        match bus.next(Duration::from_millis(300)) {
            Ok(Some(m)) => {
                if state.handle(&mut bus, &m).is_err() {
                    break;
                }
            }
            Ok(None) => {}
            Err(_) => break,
        }
        // Onay işaretleri ya da dil değiştiyse açık duran menü de yenilensin.
        state.refresh(&mut bus, None);
    }
    state.hosted.store(false, Ordering::Relaxed);
}

pub struct Tray {
    quit: Arc<AtomicBool>,
    hosted: Arc<AtomicBool>,
    closer: Option<std::os::unix::net::UnixStream>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Tray {
    /// Simgeyi yayımlar. `send`, menüden bir komut seçildiğinde simgenin iş parçacığında çağrılır.
    pub fn spawn(flags: Arc<AtomicU32>, send: Box<dyn Fn(TrayCmd) + Send>) -> Option<Tray> {
        let mut bus = match Bus::session() {
            Ok(bus) => bus,
            Err(e) => {
                note!("sistem tepsisi simgesi: {}", "tray icon: {}", e);
                return None;
            }
        };
        // Simgeler, veri yolunda bu kalıptaki bir adla tanınır.
        let name = format!("org.kde.StatusNotifierItem-{}-1", std::process::id());
        let mut w = Writer::new();
        w.string(&name);
        // 4: ad başkasındaysa sıraya girme.
        w.u32(4);
        // Yanıt 1 ya da 4 ise ad bizimdir; değilse veri yolunun verdiği adla kaydolunur.
        let name = match bus.call(dbus::BUS, dbus::BUS_PATH, dbus::BUS, "RequestName", "su", w.buf).ok().and_then(|m| m.reader().u32()) {
            Some(1 | 4) => name,
            _ => bus.name.clone(),
        };
        let (quit, hosted) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let closer = bus.closer();
        let screens = screens::list();
        let built = (flags.load(Ordering::Relaxed), lang::current(), screens);
        let state = State { send, flags, hosted: hosted.clone(), name, menu: build_menu(built.0, built.1, &built.2), revision: 1, built, announced: false };
        let stop = quit.clone();
        let thread = std::thread::Builder::new().name("tray".into()).spawn(move || run(bus, state, stop)).ok()?;
        Some(Tray { quit, hosted, closer, thread: Some(thread) })
    }

    /// Simgeyi gösteren bir tepsi var mı? Yoksa ayarlara ve çıkışa menüden ulaşılamaz.
    pub fn hosted(&self) -> bool {
        self.hosted.load(Ordering::Relaxed)
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        self.quit.store(true, Ordering::Relaxed);
        // Bağlantı kapanınca iş parçacığının beklediği okuma hemen döner.
        if let Some(stream) = self.closer.take() {
            let _ = stream.shutdown(std::net::Shutdown::Both);
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys::linux::dbus::Reader;

    fn two_screens() -> [Screen; 2] {
        [Screen { x: 0, y: 0, w: 1920, h: 1080, primary: true }, Screen { x: 1920, y: 4, w: 1920, h: 1080, primary: false }]
    }

    fn labels(item: &Item) -> Vec<&str> {
        item.children.iter().map(|c| c.label.as_str()).collect()
    }

    #[test]
    fn the_menu_has_the_same_items_as_on_windows() {
        let menu = build_menu(F_WALLPAPER | F_DEMO | (2 << F_SCREEN_SHIFT), Lang::En, &two_screens());
        // Sıra: kipler, ekran, ayırıcı, görünüm, ayırıcı, dil, ayırıcı, açılış ve çıkış.
        let ids: Vec<i32> = menu.children.iter().map(|c| c.id).collect();
        assert_eq!(ids, [1, 2, SCREEN_MENU, SEPARATOR, 4, 3, 5, 6, 7, SEPARATOR + 1, LANG_MENU, SEPARATOR + 2, 8, 9]);
        assert_eq!(menu.find(1).unwrap().check, Some(true));
        assert_eq!(menu.find(4).unwrap().check, Some(false));
        assert_eq!(menu.find(6).unwrap().check, Some(true));
        assert_eq!(menu.find(9).unwrap().label, "Quit");
        // Ekran alt menüsü: her ekran ve "hepsi"; seçili olan işaretli.
        let screens = menu.find(SCREEN_MENU).unwrap();
        assert_eq!(labels(screens), ["Main screen (1920×1080)", "Screen 2, right (1920×1080)", "All screens (one wide aquarium)"]);
        assert_eq!(screens.children.iter().map(|c| c.check).collect::<Vec<_>>(), [Some(false), Some(true), Some(false)]);
        // Her öğenin numarası, tıklanınca doğru komuta dönüşür.
        assert_eq!(command_for(screens.children[2].id, 2), Some(TrayCmd::Screen(Choice::All.code())));
        // Numaralar tekrarsızdır: tepsi, öğeleri bunlarla ayırt eder.
        let mut all = Vec::new();
        menu.each(&mut all);
        let mut seen: Vec<i32> = all.iter().map(|i| i.id).collect();
        seen.sort();
        let count = seen.len();
        seen.dedup();
        assert_eq!(seen.len(), count);
    }

    #[test]
    fn the_menu_is_written_in_every_language_and_marks_the_chosen_one() {
        for lang in lang::ALL {
            let code = lang.index() as u32 + 1;
            let menu = build_menu(code << F_LANG_SHIFT, lang, &two_screens()[..1]);
            // Tek ekranda ekran alt menüsü yoktur.
            assert!(menu.find(SCREEN_MENU).is_none());
            assert_eq!(menu.find(9).unwrap().label, lang::in_lang(Msg::MenuQuit, lang));
            let langs = menu.find(LANG_MENU).unwrap();
            assert!(langs.label.contains("Language"), "{lang:?}");
            assert_eq!(langs.children.len(), lang::COUNT + 1);
            for other in lang::ALL {
                let item = langs.find((LANG_ID + 1) as i32 + other.index() as i32).unwrap();
                assert_eq!(item.label, other.native_name());
                assert_eq!(item.check, Some(other == lang), "{lang:?}: {other:?}");
            }
            assert_eq!(langs.find(LANG_ID as i32).unwrap().check, Some(false));
        }
        // Dil seçilmemişse "sistemin dili" işaretlidir.
        let menu = build_menu(0, Lang::En, &two_screens());
        assert_eq!(menu.find(LANG_ID as i32).unwrap().check, Some(true));
    }

    /// Yazılan menü ağacını, bir tepsinin okuyacağı gibi geri okur: (numara, etiket, işaret, alt öğe sayısı).
    fn read_node(r: &mut Reader, out: &mut Vec<(i32, String, Option<i32>, usize)>) {
        r.pad(8);
        let id = r.i32().unwrap();
        let (mut label, mut state) = (String::new(), None);
        let end = r.array(8).unwrap();
        while r.at < end {
            r.pad(8);
            let key = r.string().unwrap();
            match (key, r.signature().unwrap()) {
                ("label" | "type", "s") => label = r.string().unwrap().to_string(),
                ("toggle-state", "i") => state = r.i32(),
                (_, kind) => assert_eq!(r.skip(kind), Some("")),
            }
        }
        let at = out.len();
        out.push((id, label, state, 0));
        let end = r.array(1).unwrap();
        let mut children = 0;
        while r.at < end {
            assert_eq!(r.signature(), Some("(ia{sv}av)"));
            read_node(r, out);
            children += 1;
        }
        out[at].3 = children;
    }

    #[test]
    fn the_menu_tree_is_sent_in_the_shape_trays_expect() {
        let menu = build_menu(F_PANEL | (255 << F_SCREEN_SHIFT), Lang::Tr, &two_screens());
        let mut w = Writer::new();
        write_node(&mut w, &menu, -1);
        let mut r = Reader::new(&w.buf, true);
        let mut nodes = Vec::new();
        read_node(&mut r, &mut nodes);
        assert_eq!(r.at, w.buf.len(), "ağacın sonunda okunmamış bayt kalmamalı");
        assert_eq!(nodes[0], (0, String::new(), None, menu.children.len()));
        assert!(nodes.contains(&(4, "Bilgi paneli".to_string(), Some(1), 0)));
        assert!(nodes.contains(&(SEPARATOR, "separator".to_string(), None, 0)));
        assert!(nodes.contains(&(SCREEN_MENU, "Ekran".to_string(), None, 3)));
        // "Hepsi" seçili: son seçenek işaretli.
        assert!(nodes.contains(&((SCREEN_ID + 3) as i32, "Bütün ekranlar (tek geniş akvaryum)".to_string(), Some(1), 0)));
        assert_eq!(nodes.len(), 1 + menu.children.len() + 3 + lang::COUNT + 1);
        // Derinlik 1: yalnızca ilk düzey; alt menülerin içi gönderilmez.
        let mut w = Writer::new();
        write_node(&mut w, &menu, 1);
        let mut nodes = Vec::new();
        read_node(&mut Reader::new(&w.buf, true), &mut nodes);
        assert_eq!(nodes.len(), 1 + menu.children.len());
    }

    #[test]
    fn the_icon_and_its_properties_are_well_formed() {
        // Değer iletinin neresine düşerse düşsün (hizası ne olursa olsun) tam ve doğru okunmalı.
        for lead in 0..8usize {
            for (names, write) in [(&ITEM_PROPERTIES[..], write_item_property as fn(&mut Writer, &str) -> bool), (&MENU_PROPERTIES[..], write_menu_property)] {
                for name in names {
                    let mut w = Writer::new();
                    w.buf.resize(lead, 0);
                    assert!(write(&mut w, name), "{name} yok");
                    let mut r = Reader::new(&w.buf, true);
                    r.at = lead;
                    assert_eq!(r.skip("v"), Some(""), "{name}, baştaki bayt sayısı {lead}");
                    assert_eq!(r.at, w.buf.len(), "{name}, baştaki bayt sayısı {lead}");
                }
            }
        }
        assert!(!write_item_property(&mut Writer::new(), "Olmayan"));
        // Simge: dört boy; her biri kare ve piksel başına dört bayt.
        let mut w = Writer::new();
        write_icons(&mut w);
        let mut r = Reader::new(&w.buf, true);
        let end = r.array(8).unwrap();
        let mut sizes = Vec::new();
        while r.at < end {
            r.pad(8);
            let (w, h) = (r.i32().unwrap(), r.i32().unwrap());
            let pixels = r.array(1).unwrap();
            assert_eq!(pixels - r.at, (w * h * 4) as usize);
            r.at = pixels;
            sizes.push((w, h));
        }
        assert_eq!(sizes, [(22, 22), (32, 32), (48, 48), (64, 64)]);
    }
}
