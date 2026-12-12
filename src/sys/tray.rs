//! Bildirim alanı simgesi ve sağ tık menüsü.
//!
//! Duvar kâğıdı modunda pencere klavye ve fare almaz; ayarlara ve çıkışa buradan ulaşılır.
//! Simge kendi iş parçacığında, gizli bir pencereyle çalışır.

use crate::lang;
#[cfg(any(windows, target_os = "macos", test))]
use crate::lang::Lang;
#[cfg(any(windows, target_os = "macos"))]
use crate::lang::Msg;
#[cfg(any(windows, target_os = "macos"))]
use crate::sys::screens;
use crate::sys::screens::Choice;
#[cfg(windows)]
use crate::sys::screens::Screen;
#[cfg(windows)]
use std::ptr::{null, null_mut};
#[cfg(any(windows, target_os = "macos"))]
use std::sync::atomic::{AtomicU32, Ordering};
#[cfg(any(windows, target_os = "macos"))]
use std::sync::Arc;
#[cfg(windows)]
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
#[cfg(windows)]
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
#[cfg(windows)]
use windows_sys::Win32::UI::Shell::{Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW};
#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayCmd {
    ToggleWallpaper,
    Fullscreen,
    Labels,
    Panel,
    TimeOfDay,
    Demo,
    Screenshot,
    Autostart,
    /// Dil (`lang::choice_code`: 0 Windows'un dili, öteki değerler dil sırası + 1).
    Language(u8),
    /// Akvaryumun gösterileceği ekran (`screens::Choice::code`: 255 hepsi, ötekiler ekran numarası).
    Screen(u8),
    /// Windows ekran düzeninin değiştiğini bildirdi (ekran takıldı, çıkarıldı, çözünürlük değişti).
    DisplaysChanged,
    Quit,
}

/// Menüdeki onay işaretleri için uygulamanın durumu.
pub const F_WALLPAPER: u32 = 1;
pub const F_PANEL: u32 = 2;
pub const F_DEMO: u32 = 4;
pub const F_AUTOSTART: u32 = 8;
/// Seçili dilin kodu bayrakların 16-19. bitlerinde durur (0 = Windows'un dili).
pub const F_LANG_SHIFT: u32 = 16;
/// Seçili ekranın kodu bayrakların 8-15. bitlerinde durur.
pub const F_SCREEN_SHIFT: u32 = 8;

/// Ekran alt menüsündeki öğelerin numaraları bundan sonra başlar.
pub(crate) const SCREEN_ID: u32 = 100;
/// Dil alt menüsündeki öğeler: bu numara "Windows'un dili", sonrakiler diller.
pub(crate) const LANG_ID: u32 = 200;

#[cfg(windows)]
const WM_TRAY: u32 = WM_APP + 1;

#[cfg(windows)]
struct State {
    send: Box<dyn Fn(TrayCmd) + Send>,
    flags: Arc<AtomicU32>,
    nid: NOTIFYICONDATAW,
    taskbar_created: u32,
}

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Menüyü verilen dilde ve durumda kurar. Ekran alt menüsü yalnızca birden çok ekran varken eklenir.
#[cfg(windows)]
unsafe fn build_menu(flags: u32, lang: Lang, screens: &[Screen]) -> HMENU {
    let t = |m: Msg| wide(lang::in_lang(m, lang));
    let check = |bit: u32| if flags & bit != 0 { MF_CHECKED } else { MF_UNCHECKED };
    let menu = CreatePopupMenu();
    AppendMenuW(menu, MF_STRING | check(F_WALLPAPER), 1, t(Msg::MenuWallpaper).as_ptr());
    AppendMenuW(menu, MF_STRING, 2, t(Msg::MenuFullscreen).as_ptr());
    // Birden çok ekran varsa: akvaryum hangisinde (ya da hepsinde) gösterilsin?
    let count = screens.len() as u32;
    if count >= 2 {
        let sub = CreatePopupMenu();
        for i in 0..screens.len() {
            AppendMenuW(sub, MF_STRING, (SCREEN_ID + 1) as usize + i, wide(&screens::describe(screens, i, lang)).as_ptr());
        }
        AppendMenuW(sub, MF_STRING, (SCREEN_ID + 1 + count) as usize, t(Msg::MenuAllScreens).as_ptr());
        let checked = match Choice::from_code((flags >> F_SCREEN_SHIFT) as u8).effective(screens.len()) {
            Choice::One(n) => n as u32,
            Choice::All => count + 1,
        };
        CheckMenuRadioItem(sub, SCREEN_ID + 1, SCREEN_ID + 1 + count, SCREEN_ID + checked, MF_BYCOMMAND);
        // Alt menü, ana menüyle birlikte yok edilir.
        AppendMenuW(menu, MF_POPUP, sub as usize, t(Msg::MenuScreen).as_ptr());
    }
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    AppendMenuW(menu, MF_STRING | check(F_PANEL), 4, t(Msg::MenuPanel).as_ptr());
    AppendMenuW(menu, MF_STRING, 3, t(Msg::MenuLabels).as_ptr());
    AppendMenuW(menu, MF_STRING, 5, t(Msg::MenuTime).as_ptr());
    AppendMenuW(menu, MF_STRING | check(F_DEMO), 6, t(Msg::MenuDemo).as_ptr());
    AppendMenuW(menu, MF_STRING, 7, t(Msg::MenuScreenshot).as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    // Dil alt menüsü: her dil kendi adıyla yazılır. Başlıkta "Language" sözcüğü de durur ki
    // tanımadığı bir dile geçmiş biri menüyü yine bulabilsin.
    let langs = CreatePopupMenu();
    AppendMenuW(langs, MF_STRING, LANG_ID as usize, t(Msg::MenuLanguageAuto).as_ptr());
    for l in lang::ALL {
        AppendMenuW(langs, MF_STRING, (LANG_ID + 1) as usize + l.index(), wide(l.native_name()).as_ptr());
    }
    let chosen = ((flags >> F_LANG_SHIFT) & 0xF).min(lang::COUNT as u32);
    CheckMenuRadioItem(langs, LANG_ID, LANG_ID + lang::COUNT as u32, LANG_ID + chosen, MF_BYCOMMAND);
    let title = if lang == Lang::En { "Language".to_string() } else { format!("{} / Language", lang::in_lang(Msg::MenuLanguage, lang)) };
    AppendMenuW(menu, MF_POPUP, langs as usize, wide(&title).as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    AppendMenuW(menu, MF_STRING | check(F_AUTOSTART), 8, t(Msg::MenuAutostart).as_ptr());
    AppendMenuW(menu, MF_STRING, 9, t(Msg::MenuQuit).as_ptr());
    menu
}

/// Seçilen menü öğesinin numarasından komuta. `screen_count`, menü kurulurken bağlı olan ekran sayısıdır.
pub(crate) fn command_for(id: i32, screen_count: u32) -> Option<TrayCmd> {
    match id {
        1 => Some(TrayCmd::ToggleWallpaper),
        2 => Some(TrayCmd::Fullscreen),
        3 => Some(TrayCmd::Labels),
        4 => Some(TrayCmd::Panel),
        5 => Some(TrayCmd::TimeOfDay),
        6 => Some(TrayCmd::Demo),
        7 => Some(TrayCmd::Screenshot),
        8 => Some(TrayCmd::Autostart),
        9 => Some(TrayCmd::Quit),
        n if n >= LANG_ID as i32 && n <= (LANG_ID + lang::COUNT as u32) as i32 => Some(TrayCmd::Language((n - LANG_ID as i32) as u8)),
        n if screen_count >= 2 && n > SCREEN_ID as i32 && n <= (SCREEN_ID + screen_count + 1) as i32 => {
            let k = (n - SCREEN_ID as i32) as u32;
            Some(TrayCmd::Screen(if k > screen_count { Choice::All.code() } else { k as u8 }))
        }
        _ => None,
    }
}

#[cfg(windows)]
unsafe fn show_menu(hwnd: HWND, st: &State) {
    // Menü her açılışta geçerli dilde ve o an bağlı ekranlarla kurulur.
    let screens = screens::list();
    let menu = build_menu(st.flags.load(Ordering::Relaxed), lang::current(), &screens);
    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    // Menü, dışına tıklanınca kapanabilsin diye pencere öne alınır.
    SetForegroundWindow(hwnd);
    let id = TrackPopupMenu(menu, TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY, pt.x, pt.y, 0, hwnd, null());
    PostMessageW(hwnd, WM_NULL, 0, 0);
    DestroyMenu(menu);
    if let Some(c) = command_for(id, screens.len() as u32) {
        (st.send)(c);
    }
}

#[cfg(windows)]
unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let st = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const State;
    if !st.is_null() {
        let st = &*st;
        if msg == WM_TRAY {
            match lparam as u32 {
                WM_RBUTTONUP | WM_CONTEXTMENU | WM_LBUTTONUP => show_menu(hwnd, st),
                WM_LBUTTONDBLCLK => (st.send)(TrayCmd::ToggleWallpaper),
                _ => {}
            }
            return 0;
        }
        // Ekran takıldı, çıkarıldı ya da çözünürlük değişti: duvar kâğıdı yeniden yerleşsin.
        if msg == WM_DISPLAYCHANGE {
            (st.send)(TrayCmd::DisplaysChanged);
        }
        // Gezgin yeniden başlarsa simge kaybolur; yeniden eklenir.
        if msg == st.taskbar_created && msg != 0 {
            Shell_NotifyIconW(NIM_ADD, &st.nid);
            return 0;
        }
        if msg == WM_DESTROY {
            Shell_NotifyIconW(NIM_DELETE, &st.nid);
            PostQuitMessage(0);
            return 0;
        }
    }
    if msg == WM_CLOSE {
        DestroyWindow(hwnd);
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

#[cfg(windows)]
pub struct Tray {
    hwnd: isize,
    thread: Option<std::thread::JoinHandle<()>>,
}

#[cfg(windows)]
impl Tray {
    /// Simgeyi oluşturur. `send`, menüden bir komut seçildiğinde simgenin iş parçacığında çağrılır.
    pub fn spawn(flags: Arc<AtomicU32>, send: Box<dyn Fn(TrayCmd) + Send>) -> Option<Tray> {
        let (tx, rx) = std::sync::mpsc::channel::<isize>();
        let thread = std::thread::Builder::new()
            .name("tray".into())
            .spawn(move || unsafe {
                let hinst = GetModuleHandleW(null());
                let class = wide("PcAquariumTray");
                let wc = WNDCLASSW {
                    style: 0,
                    lpfnWndProc: Some(wndproc),
                    cbClsExtra: 0,
                    cbWndExtra: 0,
                    hInstance: hinst,
                    hIcon: null_mut(),
                    hCursor: null_mut(),
                    hbrBackground: null_mut(),
                    lpszMenuName: null(),
                    lpszClassName: class.as_ptr(),
                };
                RegisterClassW(&wc);
                let hwnd = CreateWindowExW(0, class.as_ptr(), wide("PC Aquarium").as_ptr(), WS_OVERLAPPED, 0, 0, 0, 0, null_mut(), null_mut(), hinst, null());
                if hwnd.is_null() {
                    let _ = tx.send(0);
                    return;
                }

                // Simge: 32×32, BGRA, yukarıdan aşağı.
                let rgba = super::icon_rgba(32);
                let mut bgra = rgba.clone();
                for p in bgra.chunks_exact_mut(4) {
                    p.swap(0, 2);
                }
                let mask = vec![0u8; 32 * 4];
                let icon = CreateIcon(hinst, 32, 32, 1, 32, mask.as_ptr(), bgra.as_ptr());

                let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
                nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
                nid.hWnd = hwnd;
                nid.uID = 1;
                nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
                nid.uCallbackMessage = WM_TRAY;
                nid.hIcon = icon;
                // İpucu yalnızca uygulamanın adıdır: dil değişse de doğru kalır.
                let tip = wide("PC Aquarium");
                for (i, c) in tip.iter().take(127).enumerate() {
                    nid.szTip[i] = *c;
                }
                let state = Box::new(State { send, flags, nid, taskbar_created: RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) });
                let ptr = Box::into_raw(state);
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);
                let added = Shell_NotifyIconW(NIM_ADD, &(*ptr).nid) != 0;
                note!("bildirim alanı simgesi: {}", "notification-area icon: {}", if added { crate::sys::tr("eklendi", "added") } else { crate::sys::tr("eklenemedi", "could not be added") });
                let _ = tx.send(hwnd as isize);

                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                drop(Box::from_raw(ptr));
                if !icon.is_null() {
                    DestroyIcon(icon);
                }
            })
            .ok()?;
        match rx.recv_timeout(std::time::Duration::from_secs(3)) {
            Ok(h) if h != 0 => Some(Tray { hwnd: h, thread: Some(thread) }),
            _ => None,
        }
    }
}

#[cfg(windows)]
impl Drop for Tray {
    fn drop(&mut self) {
        unsafe { PostMessageW(self.hwnd as HWND, WM_CLOSE, 0, 0) };
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(target_os = "macos")]
struct MacState {
    send: Box<dyn Fn(TrayCmd)>,
    flags: Arc<AtomicU32>,
    screen_count: AtomicU32,
}

#[cfg(target_os = "macos")]
pub struct Tray {
    ptr: *mut std::ffi::c_void,
    state: *mut MacState,
}

#[cfg(target_os = "macos")]
impl Tray {
    pub fn spawn(flags: Arc<AtomicU32>, send: Box<dyn Fn(TrayCmd) + Send>) -> Option<Tray> {
        let icon = super::icon_rgba(64);
        let state = Box::into_raw(Box::new(MacState { send, flags, screen_count: AtomicU32::new(1) }));

        unsafe extern "C" fn fill_cb(ctx: *mut std::ffi::c_void, builder: *mut std::ffi::c_void) {
            let st = &*(ctx as *const MacState);
            let flags = st.flags.load(Ordering::Relaxed);
            let lang = lang::current();
            let screens = screens::list();
            st.screen_count.store(screens.len() as u32, Ordering::Relaxed);

            let add = |sub: *mut std::ffi::c_void, text: &str, id: i32, checked: bool| {
                if let Ok(c) = std::ffi::CString::new(text) {
                    super::macos_ffi::pa_menu_add_item(builder, sub, c.as_ptr(), id, if checked { 1 } else { 0 });
                }
            };
            let t = |m: Msg| lang::in_lang(m, lang);
            let on = |bit: u32| flags & bit != 0;

            add(std::ptr::null_mut(), t(Msg::MenuWallpaper), 1, on(F_WALLPAPER));
            add(std::ptr::null_mut(), t(Msg::MenuFullscreen), 2, false);

            let count = screens.len() as u32;
            if count >= 2 {
                if let Ok(title) = std::ffi::CString::new(t(Msg::MenuScreen)) {
                    let sub = super::macos_ffi::pa_menu_add_submenu(builder, title.as_ptr());
                    let checked_idx = match Choice::from_code((flags >> F_SCREEN_SHIFT) as u8).effective(screens.len()) {
                        Choice::One(n) => n as u32,
                        Choice::All => count + 1,
                    };
                    for i in 0..screens.len() {
                        let id = (SCREEN_ID + 1) as i32 + i as i32;
                        add(sub, &screens::describe(&screens, i, lang), id, i as u32 + 1 == checked_idx);
                    }
                    add(sub, t(Msg::MenuAllScreens), (SCREEN_ID + 1 + count) as i32, checked_idx == count + 1);
                }
            }

            super::macos_ffi::pa_menu_add_sep(builder);
            add(std::ptr::null_mut(), t(Msg::MenuPanel), 4, on(F_PANEL));
            add(std::ptr::null_mut(), t(Msg::MenuLabels), 3, false);
            add(std::ptr::null_mut(), t(Msg::MenuTime), 5, false);
            add(std::ptr::null_mut(), t(Msg::MenuDemo), 6, on(F_DEMO));
            add(std::ptr::null_mut(), t(Msg::MenuScreenshot), 7, false);
            super::macos_ffi::pa_menu_add_sep(builder);

            let lang_title = if lang == Lang::En { "Language".to_string() } else { format!("{} / Language", t(Msg::MenuLanguage)) };
            if let Ok(title) = std::ffi::CString::new(lang_title) {
                let langs = super::macos_ffi::pa_menu_add_submenu(builder, title.as_ptr());
                let chosen = ((flags >> F_LANG_SHIFT) & 0xF).min(lang::COUNT as u32);
                add(langs, t(Msg::MenuLanguageAuto), LANG_ID as i32, chosen == 0);
                for l in lang::ALL {
                    let id = (LANG_ID + 1) as i32 + l.index() as i32;
                    add(langs, l.native_name(), id, l.index() as u32 + 1 == chosen);
                }
            }

            super::macos_ffi::pa_menu_add_sep(builder);
            add(std::ptr::null_mut(), t(Msg::MenuAutostart), 8, on(F_AUTOSTART));
            add(std::ptr::null_mut(), t(Msg::MenuQuit), 9, false);
        }

        unsafe extern "C" fn cmd_cb(ctx: *mut std::ffi::c_void, id: i32) {
            let st = &*(ctx as *const MacState);
            let count = st.screen_count.load(Ordering::Relaxed);
            if let Some(c) = command_for(id, count) {
                (st.send)(c);
            }
        }

        unsafe extern "C" fn display_cb(ctx: *mut std::ffi::c_void) {
            let st = &*(ctx as *const MacState);
            (st.send)(TrayCmd::DisplaysChanged);
        }

        let ptr = unsafe { super::macos_ffi::pa_tray_create(icon.as_ptr(), 64, state as *mut std::ffi::c_void, fill_cb, cmd_cb, display_cb) };
        if ptr.is_null() {
            unsafe { drop(Box::from_raw(state)) };
            return None;
        }
        Some(Tray { ptr, state })
    }
}

#[cfg(target_os = "macos")]
impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            super::macos_ffi::pa_tray_destroy(self.ptr);
            drop(Box::from_raw(self.state));
        }
    }
}

/// Linux'ta simge D-Bus üstünden yayımlanır (bkz. `linux::tray`).
#[cfg(target_os = "linux")]
pub use super::linux::tray::Tray;

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    fn two_screens() -> [Screen; 2] {
        [Screen { x: 0, y: 0, w: 1920, h: 1080, primary: true }, Screen { x: 1920, y: 4, w: 1920, h: 1080, primary: false }]
    }

    #[cfg(windows)]
    fn text(menu: HMENU, item: u32, by: u32) -> String {
        let mut buf = [0u16; 160];
        let n = unsafe { GetMenuStringW(menu, item, buf.as_mut_ptr(), buf.len() as i32, by) };
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }

    /// Ana menüdeki alt menüler, sırasıyla: (konum, alt menü).
    #[cfg(windows)]
    fn submenus(menu: HMENU) -> Vec<(i32, HMENU)> {
        unsafe { (0..GetMenuItemCount(menu)).map(|i| (i, GetSubMenu(menu, i))).filter(|m| !m.1.is_null()).collect() }
    }

    #[test]
    fn menu_items_map_back_to_commands() {
        assert_eq!(command_for(1, 2), Some(TrayCmd::ToggleWallpaper));
        assert_eq!(command_for(9, 2), Some(TrayCmd::Quit));
        assert_eq!(command_for(101, 2), Some(TrayCmd::Screen(1)));
        assert_eq!(command_for(102, 2), Some(TrayCmd::Screen(2)));
        assert_eq!(command_for(103, 2), Some(TrayCmd::Screen(Choice::All.code())));
        assert_eq!(command_for(104, 2), None);
        assert_eq!(command_for(104, 3), Some(TrayCmd::Screen(Choice::All.code())));
        // Tek ekranda ekran alt menüsü yoktur; menü seçim yapılmadan kapanırsa numara 0 gelir.
        assert_eq!(command_for(101, 1), None);
        assert_eq!(command_for(0, 2), None);
        // Dil: ilk öğe Windows'un dili, sonrakiler diller; ekran sayısından bağımsızdır.
        assert_eq!(command_for(200, 1), Some(TrayCmd::Language(0)));
        assert_eq!(command_for(201, 1), Some(TrayCmd::Language(1)));
        assert_eq!(command_for(200 + lang::COUNT as i32, 2), Some(TrayCmd::Language(lang::COUNT as u8)));
        assert_eq!(command_for(201 + lang::COUNT as i32, 2), None);
        assert_eq!(lang::choice_from_code(3), Some(Lang::De));
        // Eski sürümün dil öğelerinin numaraları artık hiçbir şey yapmaz.
        assert_eq!(command_for(12, 1), None);
    }

    #[cfg(windows)]
    #[test]
    fn the_screen_submenu_lists_every_screen_and_marks_the_current_one() {
        let screens = two_screens();
        // (seçim kodu, işaretli olması gereken öğe): olmayan bir ekran seçiliyse ana ekran işaretlenir.
        for (code, marked) in [(1u32, 101u32), (2, 102), (255, 103), (7, 101)] {
            unsafe {
                let menu = build_menu((code << F_SCREEN_SHIFT) | F_WALLPAPER, Lang::En, &screens);
                let sub = submenus(menu).first().expect("ekran alt menüsü yok").1;
                assert_eq!(GetMenuItemCount(sub), 3);
                for id in 101..=103u32 {
                    assert_eq!(GetMenuState(sub, id, MF_BYCOMMAND) & MF_CHECKED != 0, id == marked, "seçim {code}: öğe {id}");
                }
                assert_eq!(text(sub, 101, MF_BYCOMMAND), "Main screen (1920×1080)");
                assert_eq!(text(sub, 102, MF_BYCOMMAND), "Screen 2, right (1920×1080)");
                assert_eq!(text(sub, 103, MF_BYCOMMAND), "All screens (one wide aquarium)");
                // Öteki öğeler yerinde: duvar kâğıdı işaretli, çıkış var.
                assert!(GetMenuState(menu, 1, MF_BYCOMMAND) & MF_CHECKED != 0);
                assert_eq!(text(menu, 9, MF_BYCOMMAND), "Quit");
                DestroyMenu(menu);
            }
        }
        unsafe {
            let menu = build_menu(2 << F_SCREEN_SHIFT, Lang::Tr, &screens);
            let sub = submenus(menu).first().expect("ekran alt menüsü yok").1;
            assert_eq!(text(sub, 102, MF_BYCOMMAND), "2. ekran, sağda (1920×1080)");
            assert_eq!(text(sub, 103, MF_BYCOMMAND), "Bütün ekranlar (tek geniş akvaryum)");
            DestroyMenu(menu);
            // Tek ekranda ekran alt menüsü eklenmez; yalnızca dil alt menüsü kalır.
            let menu = build_menu(0, Lang::Tr, &screens[..1]);
            assert_eq!(submenus(menu).len(), 1);
            assert_eq!(text(menu, 9, MF_BYCOMMAND), "Çıkış");
            DestroyMenu(menu);
        }
    }

    #[cfg(windows)]
    #[test]
    fn the_menu_is_written_in_every_language_and_marks_the_chosen_one() {
        let screens = two_screens();
        for lang in lang::ALL {
            unsafe {
                // Bu dil elle seçilmiş olsun.
                let code = lang.index() as u32 + 1;
                let menu = build_menu(code << F_LANG_SHIFT, lang, &screens);
                assert_eq!(text(menu, 9, MF_BYCOMMAND), lang::in_lang(Msg::MenuQuit, lang));
                assert_eq!(text(menu, 1, MF_BYCOMMAND), lang::in_lang(Msg::MenuWallpaper, lang));
                let subs = submenus(menu);
                assert_eq!(subs.len(), 2, "{lang:?}: ekran ve dil alt menüleri olmalı");
                let (at, langs) = subs[1];
                // Başlıkta her dilde "Language" sözcüğü de geçer.
                assert!(text(menu, at as u32, MF_BYPOSITION).contains("Language"), "{lang:?}");
                assert_eq!(GetMenuItemCount(langs), lang::COUNT as i32 + 1);
                assert_eq!(text(langs, 200, MF_BYCOMMAND), lang::in_lang(Msg::MenuLanguageAuto, lang));
                for other in lang::ALL {
                    let id = 201 + other.index() as u32;
                    // Diller her zaman kendi adlarıyla yazılır.
                    assert_eq!(text(langs, id, MF_BYCOMMAND), other.native_name());
                    assert_eq!(GetMenuState(langs, id, MF_BYCOMMAND) & MF_CHECKED != 0, other == lang, "{lang:?}: {other:?}");
                }
                assert_eq!(GetMenuState(langs, 200, MF_BYCOMMAND) & MF_CHECKED, 0);
                DestroyMenu(menu);
            }
        }
        unsafe {
            // Dil seçilmemişse "Windows'un dili" işaretlidir.
            let menu = build_menu(0, Lang::En, &screens);
            let langs = submenus(menu)[1].1;
            assert!(GetMenuState(langs, 200, MF_BYCOMMAND) & MF_CHECKED != 0);
            assert_eq!(text(langs, 203, MF_BYCOMMAND), "Deutsch");
            assert_eq!(text(langs, 208, MF_BYCOMMAND), "Русский");
            DestroyMenu(menu);
        }
    }
}
