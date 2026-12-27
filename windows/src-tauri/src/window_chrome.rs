#[cfg(target_os = "windows")]
mod imp {
use serde::Serialize;
use std::cell::RefCell;
use tauri::{AppHandle, Emitter, Manager};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWCP_DONOTROUND, DWMWCP_ROUND, DWMWA_BORDER_COLOR,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
};
use windows::Win32::Graphics::Gdi::{ClientToScreen, ScreenToClient};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TrackMouseEvent, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT,
};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, EnableMenuItem, EnumChildWindows, FindWindowExW,
    GetClientRect, GetSystemMenu, GetWindowThreadProcessId, IsZoomed, PostMessageW,
    SetForegroundWindow, ShowWindow, TrackPopupMenuEx, HTCAPTION, HTMAXBUTTON, HTTOP, HTTOPLEFT,
    HTTOPRIGHT, MF_BYCOMMAND, MF_ENABLED, MF_GRAYED, MF_SEPARATOR, MF_STRING,
    SC_CLOSE, SC_MAXIMIZE, SC_MINIMIZE, SC_MOVE, SC_RESTORE, SC_SIZE, SW_MAXIMIZE, SW_MINIMIZE,
    SW_RESTORE, TPM_LEFTALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON, TPM_TOPALIGN, WM_CREATE,
    WM_DPICHANGED, WM_NCCALCSIZE, WM_NCDESTROY, WM_NCHITTEST, WM_NCLBUTTONDBLCLK, WM_NCLBUTTONDOWN,
    WM_NCLBUTTONUP, WM_NCMOUSELEAVE, WM_NCMOUSEMOVE, WM_NCRBUTTONUP, WM_NULL, WM_PARENTNOTIFY,
    WM_SIZE, WM_SYSCOMMAND,
};
use windows_core::{w, BOOL, PCSTR};

const MAIN_SUBCLASS_ID: usize = 0x4D4F_4F4E; // "MOON"
const CHILD_SUBCLASS_ID: usize = 0x4D4F_4F4F;

#[derive(Debug, Clone, Copy)]
pub struct CssRect {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MaxBtnHoverPayload {
    pub hovered: bool,
    pub active: bool,
}

struct ChromeState {
    app: Option<AppHandle>,
    main_hwnd: Option<HWND>,
    tab_bar_height_css: f64,
    max_btn_css: Option<CssRect>,
    max_btn_hovered: bool,
    max_btn_pressed: bool,
    last_maximized: Option<bool>,
    is_fullscreen: bool,
}

impl Default for ChromeState {
    fn default() -> Self {
        Self {
            app: None,
            main_hwnd: None,
            tab_bar_height_css: 36.0,
            max_btn_css: None,
            max_btn_hovered: false,
            max_btn_pressed: false,
            last_maximized: None,
            is_fullscreen: false,
        }
    }
}

pub fn set_fullscreen_mode(active: bool) {
    let hwnd_opt = CHROME.with(|c| {
        let mut st = c.borrow_mut();
        st.is_fullscreen = active;
        st.main_hwnd
    });
    if let Some(hwnd) = hwnd_opt {
        unsafe {
            if active {
                let corner = DWMWCP_DONOTROUND;
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_WINDOW_CORNER_PREFERENCE,
                    std::ptr::addr_of!(corner).cast(),
                    std::mem::size_of_val(&corner) as u32,
                );
            } else {
                apply_dwm_window_style(hwnd);
            }
        }
    }
}

thread_local! {
    static CHROME: RefCell<ChromeState> = RefCell::new(ChromeState::default());
}

#[inline]
fn get_x_lparam(lparam: LPARAM) -> i32 {
    (lparam.0 & 0xFFFF) as u16 as i16 as i32
}

#[inline]
fn get_y_lparam(lparam: LPARAM) -> i32 {
    ((lparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32
}

pub fn hwnd_scale_factor(hwnd: HWND) -> f64 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi >= 96 {
        dpi as f64 / 96.0
    } else {
        1.0
    }
}

/// Force Windows 11 dark mode for native Win32 popup menus (Moon menu & system menu)
/// even when the user's Windows system theme is Light.
pub fn enable_dark_uxtheme() {
    unsafe {
        let Ok(hmod) = LoadLibraryW(w!("uxtheme.dll")) else {
            return;
        };
        if hmod.is_invalid() {
            return;
        }
        // Ordinal 135: SetPreferredAppMode(ForceDark = 2)
        if let Some(p) = GetProcAddress(hmod, PCSTR::from_raw(135usize as *const u8)) {
            let func: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(p);
            let _ = func(2);
        }
        // Ordinal 136: FlushMenuThemes()
        if let Some(p) = GetProcAddress(hmod, PCSTR::from_raw(136usize as *const u8)) {
            let func: unsafe extern "system" fn() = std::mem::transmute(p);
            func();
        }
    }
}

/// Apply native Windows 11 DWM rounded corners, dark mode frame, and subtle dark border color.
pub fn apply_dwm_window_style(main_hwnd: HWND) {
    unsafe {
        let dark: i32 = 1;
        let _ = DwmSetWindowAttribute(
            main_hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark as *const i32).cast(),
            std::mem::size_of::<i32>() as u32,
        );

        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            main_hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            std::ptr::addr_of!(corner).cast(),
            std::mem::size_of_val(&corner) as u32,
        );

        // Subtle dark border matching #252c44 (COLORREF = 0x00BBGGRR); Ghost windows get vivid purple #7B4DFF!
        let is_ghost = std::env::args().any(|a| a == "--ghost");
        let border_color: u32 = if is_ghost { 0x00FF_4D7B } else { 0x0044_2C25 };
        let _ = DwmSetWindowAttribute(
            main_hwnd,
            DWMWA_BORDER_COLOR,
            (&border_color as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        );
    }
}

/// Compute the physical-pixel rect of the Maximize/Restore button in `main_hwnd` client coords.
fn get_max_btn_phys_rect(scale: f64, client_rc: RECT) -> RECT {
    CHROME.with(|c| {
        let st = c.borrow();
        if let Some(r) = st.max_btn_css {
            RECT {
                left: (r.left * scale).round() as i32,
                top: (r.top * scale).round() as i32,
                right: (r.right * scale).round() as i32,
                bottom: (r.bottom * scale).round() as i32,
            }
        } else {
            let btn_w = (46.0 * scale).round() as i32;
            let tab_h = (st.tab_bar_height_css * scale).round() as i32;
            RECT {
                left: (client_rc.right - btn_w * 2).max(0),
                top: 0,
                right: (client_rc.right - btn_w).max(0),
                bottom: tab_h,
            }
        }
    })
}

fn emit_max_hover_if_changed(hovered: bool, active: bool) {
    let maybe_app = CHROME.with(|c| {
        let mut st = c.borrow_mut();
        if st.max_btn_hovered == hovered && st.max_btn_pressed == active {
            return None;
        }
        st.max_btn_hovered = hovered;
        st.max_btn_pressed = active;
        st.app.clone()
    });
    if let Some(app) = maybe_app {
        let _ = app.emit("win-max-state", MaxBtnHoverPayload { hovered, active });
    }
}

fn emit_maximized_if_changed(main_hwnd: HWND) {
    let is_max = unsafe { IsZoomed(main_hwnd).as_bool() };
    let maybe_app = CHROME.with(|c| {
        let mut st = c.borrow_mut();
        if st.last_maximized == Some(is_max) {
            return None;
        }
        st.last_maximized = Some(is_max);
        st.app.clone()
    });
    if let Some(app) = maybe_app {
        let _ = app.emit("window-maximized", is_max);
    }
}

/// Show native Windows system menu (Restore, Move, Size, Minimize, Maximize, Close) at screen coords.
pub unsafe fn show_system_menu_at(main_hwnd: HWND, screen_x: i32, screen_y: i32) {
    let hmenu = GetSystemMenu(main_hwnd, false);
    if hmenu.is_invalid() {
        return;
    }
    let is_max = IsZoomed(main_hwnd).as_bool();
    let _ = EnableMenuItem(
        hmenu,
        SC_RESTORE,
        MF_BYCOMMAND | if is_max { MF_ENABLED } else { MF_GRAYED },
    );
    let _ = EnableMenuItem(
        hmenu,
        SC_MOVE,
        MF_BYCOMMAND | if is_max { MF_GRAYED } else { MF_ENABLED },
    );
    let _ = EnableMenuItem(
        hmenu,
        SC_SIZE,
        MF_BYCOMMAND | if is_max { MF_GRAYED } else { MF_ENABLED },
    );
    let _ = EnableMenuItem(hmenu, SC_MINIMIZE, MF_BYCOMMAND | MF_ENABLED);
    let _ = EnableMenuItem(
        hmenu,
        SC_MAXIMIZE,
        MF_BYCOMMAND | if is_max { MF_GRAYED } else { MF_ENABLED },
    );
    let _ = EnableMenuItem(hmenu, SC_CLOSE, MF_BYCOMMAND | MF_ENABLED);

    let _ = SetForegroundWindow(main_hwnd);
    let cmd = TrackPopupMenuEx(
        hmenu,
        (TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RETURNCMD | TPM_RIGHTBUTTON).0,
        screen_x,
        screen_y,
        main_hwnd,
        None,
    );
    let _ = PostMessageW(Some(main_hwnd), WM_NULL, WPARAM(0), LPARAM(0));
    if cmd.0 != 0 {
        let _ = PostMessageW(
            Some(main_hwnd),
            WM_SYSCOMMAND,
            WPARAM(cmd.0 as usize),
            LPARAM(0),
        );
    }
}

/// Subclass attached to WRY_WEBVIEW and all its in-process Chrome_WidgetWin_0 descendants
/// (including WebView2's dynamic `app-region: drag` overlay child HWNDs).
///
/// Design:
/// - Over `#tab-drag-spacer` (empty tab strip): let WebView2's own `Chrome_WidgetWin_0`
///   handle `HTCAPTION` natively (gives native drag-to-move, Aero Snap, drag-down from
///   maximized, and double-click to maximize/restore).
/// - Over `#btn-win-max`: return `HTMAXBUTTON` directly (do NOT return HTTRANSPARENT, which
///   would fall through to sibling Chrome_RenderWidgetHostHWND!) and handle hover/press/click
///   cleanly so BOTH Windows 11 Snap Layouts AND dark hover/click work seamlessly.
unsafe extern "system" fn child_nchittest_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    uid_subclass: usize,
    _ref_data: usize,
) -> LRESULT {
    match msg {
        WM_NCCALCSIZE => {
            if wparam.0 != 0 && CHROME.with(|c| c.borrow().is_fullscreen) {
                return LRESULT(0);
            }
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }

        WM_NCHITTEST => {
            if CHROME.with(|c| c.borrow().is_fullscreen) {
                return DefSubclassProc(hwnd, msg, wparam, lparam);
            }
            let main_hwnd = CHROME.with(|c| c.borrow().main_hwnd);
            if let Some(main_hwnd) = main_hwnd {
                let mut pt = POINT {
                    x: get_x_lparam(lparam),
                    y: get_y_lparam(lparam),
                };
                if ScreenToClient(main_hwnd, &mut pt).as_bool() {
                    let mut client_rc = RECT::default();
                    let _ = GetClientRect(main_hwnd, &mut client_rc);
                    let scale = hwnd_scale_factor(main_hwnd);
                    let max_rc = get_max_btn_phys_rect(scale, client_rc);
                    if pt.x >= max_rc.left
                        && pt.x < max_rc.right
                        && pt.y >= max_rc.top
                        && pt.y < max_rc.bottom
                    {
                        return LRESULT(HTMAXBUTTON as isize);
                    }
                }
            }
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }
        WM_NCMOUSEMOVE => {
            if wparam.0 as u32 == HTMAXBUTTON {
                let pressed = CHROME.with(|c| c.borrow().max_btn_pressed);
                emit_max_hover_if_changed(true, pressed);
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE | TME_NONCLIENT,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut tme);
                return LRESULT(0);
            } else {
                emit_max_hover_if_changed(false, false);
            }
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }
        WM_NCMOUSELEAVE => {
            emit_max_hover_if_changed(false, false);
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }
        WM_NCLBUTTONDOWN => {
            if wparam.0 as u32 == HTMAXBUTTON {
                emit_max_hover_if_changed(true, true);
                return LRESULT(0);
            }
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }
        WM_NCLBUTTONUP => {
            if wparam.0 as u32 == HTMAXBUTTON {
                let was_pressed = CHROME.with(|c| c.borrow().max_btn_pressed);
                let main_hwnd = CHROME.with(|c| c.borrow().main_hwnd);
                emit_max_hover_if_changed(false, false);
                if was_pressed {
                    if let Some(mh) = main_hwnd {
                        let is_max = IsZoomed(mh).as_bool();
                        let _ = ShowWindow(mh, if is_max { SW_RESTORE } else { SW_MAXIMIZE });
                    }
                }
                return LRESULT(0);
            }
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }
        WM_NCLBUTTONDBLCLK => {
            if wparam.0 as u32 == HTMAXBUTTON {
                return LRESULT(0);
            }
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }
        WM_NCRBUTTONUP => {
            let ht = wparam.0 as u32;
            if ht == HTCAPTION || ht == HTMAXBUTTON {
                if let Some(mh) = CHROME.with(|c| c.borrow().main_hwnd) {
                    show_system_menu_at(mh, get_x_lparam(lparam), get_y_lparam(lparam));
                    return LRESULT(0);
                }
            }
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }
        WM_PARENTNOTIFY => {
            if ((wparam.0 & 0xFFFF) as u32) == WM_CREATE {
                let child_hwnd = HWND(lparam.0 as *mut core::ffi::c_void);
                if !child_hwnd.0.is_null() {
                    let cur_pid = GetCurrentProcessId();
                    let mut cpid = 0u32;
                    let _ = GetWindowThreadProcessId(child_hwnd, Some(&mut cpid));
                    if cpid == cur_pid {
                        let _ = SetWindowSubclass(
                            child_hwnd,
                            Some(child_nchittest_proc),
                            CHILD_SUBCLASS_ID,
                            0,
                        );
                    }
                }
            }
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }
        WM_NCDESTROY => {
            let _ = RemoveWindowSubclass(hwnd, Some(child_nchittest_proc), uid_subclass);
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }
        _ => DefSubclassProc(hwnd, msg, wparam, lparam),
    }
}

/// Subclass attached to `main_hwnd` (wrapping tao's WndProc).
/// Enables:
/// - Top-edge & top-corner native resizing when restored
/// - HTMAXBUTTON hit-testing over #btn-win-max for native Windows 11 Snap Layouts flyout
/// - HTCAPTION for empty tab-strip space (native drag, Aero Snap, double-click max/restore, right-click system menu)
/// - Instant MoonBrowserTabHost & maximize-state syncing on WM_SIZE / WM_DPICHANGED
unsafe extern "system" fn main_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    uid_subclass: usize,
    _ref_data: usize,
) -> LRESULT {
    match msg {
        WM_NCCALCSIZE => {
            if wparam.0 != 0 && CHROME.with(|c| c.borrow().is_fullscreen) {
                return LRESULT(0);
            }
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }

        WM_NCHITTEST => {
            if CHROME.with(|c| c.borrow().is_fullscreen) {
                return DefSubclassProc(hwnd, msg, wparam, lparam);
            }
            let mut client_rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut client_rc);
            let mut pt = POINT {
                x: get_x_lparam(lparam),
                y: get_y_lparam(lparam),
            };
            if ScreenToClient(hwnd, &mut pt).as_bool()
                && pt.x >= 0
                && pt.x < client_rc.right
                && pt.y >= 0
                && pt.y < client_rc.bottom
            {
                let scale = hwnd_scale_factor(hwnd);
                let is_max = IsZoomed(hwnd).as_bool();

                // 1. Top edge & top corners resize (only when restored)
                if !is_max {
                    let top_border = (5.0 * scale).round() as i32;
                    let corner_w = (12.0 * scale).round() as i32;
                    if pt.y < top_border {
                        if pt.x < corner_w {
                            return LRESULT(HTTOPLEFT as isize);
                        } else if pt.x >= client_rc.right - corner_w {
                            return LRESULT(HTTOPRIGHT as isize);
                        } else {
                            return LRESULT(HTTOP as isize);
                        }
                    }
                }

                // 2. Maximize/Restore button -> HTMAXBUTTON (triggers native Win11 Snap Layouts!)
                let max_rc = get_max_btn_phys_rect(scale, client_rc);
                if pt.x >= max_rc.left
                    && pt.x < max_rc.right
                    && pt.y >= max_rc.top
                    && pt.y < max_rc.bottom
                {
                    return LRESULT(HTMAXBUTTON as isize);
                }

                // 3. Remaining tab-bar non-client region -> HTCAPTION
                //    (only reached when WebView2's app-region:drag returned HTTRANSPARENT!)
                let tab_h_px = CHROME
                    .with(|c| ((c.borrow().tab_bar_height_css + 2.0) * scale).ceil() as i32);
                if pt.y < tab_h_px {
                    return LRESULT(HTCAPTION as isize);
                }
            }
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }

        WM_NCMOUSEMOVE => {
            if wparam.0 as u32 == HTMAXBUTTON {
                let pressed = CHROME.with(|c| c.borrow().max_btn_pressed);
                emit_max_hover_if_changed(true, pressed);
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE | TME_NONCLIENT,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut tme);
            } else {
                emit_max_hover_if_changed(false, false);
            }
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }

        WM_NCMOUSELEAVE => {
            emit_max_hover_if_changed(false, false);
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }

        WM_NCLBUTTONDOWN => {
            if wparam.0 as u32 == HTMAXBUTTON {
                emit_max_hover_if_changed(true, true);
                // Swallow so DefWindowProc does not paint legacy Win95 caption chrome
                return LRESULT(0);
            }
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }

        WM_NCLBUTTONUP => {
            if wparam.0 as u32 == HTMAXBUTTON {
                let was_pressed = CHROME.with(|c| c.borrow().max_btn_pressed);
                emit_max_hover_if_changed(false, false);
                if was_pressed {
                    let is_max = IsZoomed(hwnd).as_bool();
                    let _ = ShowWindow(hwnd, if is_max { SW_RESTORE } else { SW_MAXIMIZE });
                }
                return LRESULT(0);
            }
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }

        WM_NCLBUTTONDBLCLK => {
            if wparam.0 as u32 == HTMAXBUTTON {
                return LRESULT(0);
            }
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }

        WM_NCRBUTTONUP => {
            let ht = wparam.0 as u32;
            if ht == HTCAPTION || ht == HTMAXBUTTON {
                show_system_menu_at(hwnd, get_x_lparam(lparam), get_y_lparam(lparam));
                return LRESULT(0);
            }
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }

        WM_SIZE => {
            let res = DefSubclassProc(hwnd, msg, wparam, lparam);
            emit_maximized_if_changed(hwnd);
            crate::webview_mgr::sync_bounds_now_on_main_thread();
            res
        }

        WM_DPICHANGED => {
            let res = DefSubclassProc(hwnd, msg, wparam, lparam);
            crate::webview_mgr::sync_bounds_now_on_main_thread();
            res
        }

        WM_NCDESTROY => {
            let _ = RemoveWindowSubclass(hwnd, Some(main_subclass_proc), uid_subclass);
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }

        _ => DefSubclassProc(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn enum_wry_descendants_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let cur_pid = lparam.0 as u32;
    let mut pid = 0u32;
    let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == cur_pid {
        let _ = SetWindowSubclass(hwnd, Some(child_nchittest_proc), CHILD_SUBCLASS_ID, 0);
    }
    BOOL(1)
}

unsafe fn attach_in_process_child_subclasses(wry_hwnd: HWND) {
    let cur_pid = GetCurrentProcessId();
    let mut pid = 0u32;
    let _ = GetWindowThreadProcessId(wry_hwnd, Some(&mut pid));
    if pid == cur_pid {
        let _ = SetWindowSubclass(wry_hwnd, Some(child_nchittest_proc), CHILD_SUBCLASS_ID, 0);
    }

    // Recursively subclass ALL in-process descendants of WRY_WEBVIEW
    // (including WebView2's Chrome_WidgetWin_0 host AND its dynamic app-region:drag child HWNDs)
    let _ = EnumChildWindows(
        Some(wry_hwnd),
        Some(enum_wry_descendants_proc),
        LPARAM(cur_pid as isize),
    );
}

pub fn install_window_chrome_hooks(app: &AppHandle, main_hwnd: HWND, wry_hwnd: Option<HWND>) {
    enable_dark_uxtheme();
    apply_dwm_window_style(main_hwnd);

    CHROME.with(|c| {
        let mut st = c.borrow_mut();
        st.app = Some(app.clone());
        st.main_hwnd = Some(main_hwnd);
        st.last_maximized = Some(unsafe { IsZoomed(main_hwnd).as_bool() });
    });

    unsafe {
        let _ = SetWindowSubclass(main_hwnd, Some(main_subclass_proc), MAIN_SUBCLASS_ID, 0);
        if let Some(wry) = wry_hwnd {
            if !wry.0.is_null() {
                attach_in_process_child_subclasses(wry);
            }
        }
    }
}

pub fn refresh_child_subclasses(main_hwnd: HWND) {
    unsafe {
        if let Ok(wry_hwnd) = FindWindowExW(Some(main_hwnd), None, w!("WRY_WEBVIEW"), None) {
            if !wry_hwnd.0.is_null() {
                attach_in_process_child_subclasses(wry_hwnd);
            }
        }
    }
}

pub fn update_chrome_metrics(
    app: &AppHandle,
    tab_bar_height_css: f64,
    max_btn: Option<CssRect>,
) {
    let _ = app.run_on_main_thread(move || {
        CHROME.with(|c| {
            let mut st = c.borrow_mut();
            if tab_bar_height_css >= 24.0 {
                st.tab_bar_height_css = tab_bar_height_css;
            }
            if max_btn.is_some() {
                st.max_btn_css = max_btn;
            }
            if let Some(main_hwnd) = st.main_hwnd {
                refresh_child_subclasses(main_hwnd);
            }
        });
    });
}

pub fn win_minimize(app: &AppHandle) {
    let app_clone = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(win) = app_clone.get_webview_window("main") {
            if let Ok(raw) = win.hwnd() {
                unsafe {
                    let _ = ShowWindow(HWND(raw.0 as *mut core::ffi::c_void), SW_MINIMIZE);
                }
            }
        }
    });
}

pub fn win_toggle_maximize(app: &AppHandle) {
    let app_clone = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(win) = app_clone.get_webview_window("main") {
            if let Ok(raw) = win.hwnd() {
                let hwnd = HWND(raw.0 as *mut core::ffi::c_void);
                unsafe {
                    let is_max = IsZoomed(hwnd).as_bool();
                    let _ = ShowWindow(hwnd, if is_max { SW_RESTORE } else { SW_MAXIMIZE });
                }
            }
        }
    });
}

pub fn win_is_maximized(app: &AppHandle) -> bool {
    app.get_webview_window("main")
        .and_then(|w| w.hwnd().ok())
        .map(|raw| unsafe { IsZoomed(HWND(raw.0 as *mut core::ffi::c_void)).as_bool() })
        .unwrap_or(false)
}

pub fn win_start_dragging(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.start_dragging();
    }
}

pub fn win_show_system_menu_css(app: &AppHandle, x_css: f64, y_css: f64) {
    let app_clone = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(win) = app_clone.get_webview_window("main") {
            if let Ok(raw) = win.hwnd() {
                let hwnd = HWND(raw.0 as *mut core::ffi::c_void);
                let scale = hwnd_scale_factor(hwnd);
                let mut pt = POINT {
                    x: (x_css * scale).round() as i32,
                    y: (y_css * scale).round() as i32,
                };
                unsafe {
                    let _ = ClientToScreen(hwnd, &mut pt);
                    show_system_menu_at(hwnd, pt.x, pt.y);
                }
            }
        }
    });
}

/// Show native Windows 11 dark popup menu anchored to the far-left Moon menu button.
/// Floats cleanly above MoonBrowserTabHost / WebView2 with zero page reflow or extra RAM.
/// Append menu nodes (with nested submenus) to a Win32 menu; leaf actions are collected in order.
unsafe fn append_nodes(hmenu: windows::Win32::UI::WindowsAndMessaging::HMENU, nodes: &[super::MenuNode], actions: &mut Vec<String>) {
    use windows::Win32::UI::WindowsAndMessaging::MF_POPUP;
    for n in nodes {
        if actions.len() > 4000 {
            break;
        }
        if n.separator {
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, None);
            continue;
        }
        let text = windows::core::HSTRING::from(n.label.replace('&', "&&").as_str());
        if !n.children.is_empty() {
            if let Ok(sub) = CreatePopupMenu() {
                append_nodes(sub, &n.children, actions);
                let _ = AppendMenuW(hmenu, MF_POPUP, sub.0 as usize, &text);
            }
        } else {
            actions.push(n.action.clone());
            let _ = AppendMenuW(hmenu, MF_STRING, 3000 + actions.len() - 1, &text);
        }
    }
}

/// Show a native dark menu at CSS coordinates of a window's chrome UI; returns the chosen action.
async fn track_menu(app: AppHandle, label: String, x_css: f64, y_css: f64, nodes: Vec<super::MenuNode>) -> Option<String> {
    let (tx, rx) = tokio::sync::oneshot::channel::<Option<String>>();
    let app_clone = app.clone();
    let scheduled = app.run_on_main_thread(move || {
        let Some(win) = app_clone.get_webview_window(&label).or_else(|| app_clone.get_webview_window("main")) else {
            let _ = tx.send(None);
            return;
        };
        let Ok(raw) = win.hwnd() else {
            let _ = tx.send(None);
            return;
        };
        let hwnd = HWND(raw.0 as *mut core::ffi::c_void);
        let scale = hwnd_scale_factor(hwnd);
        let mut pt = POINT {
            x: (x_css * scale).round() as i32,
            y: (y_css * scale).round() as i32,
        };
        let selected = unsafe {
            let _ = ClientToScreen(hwnd, &mut pt);
            let Ok(hmenu) = CreatePopupMenu() else {
                let _ = tx.send(None);
                return;
            };
            let mut actions: Vec<String> = Vec::new();
            append_nodes(hmenu, &nodes, &mut actions);
            let _ = SetForegroundWindow(hwnd);
            let cmd = TrackPopupMenuEx(
                hmenu,
                (TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RETURNCMD | TPM_RIGHTBUTTON).0,
                pt.x,
                pt.y,
                hwnd,
                None,
            );
            let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(hmenu);
            let idx = (cmd.0 as usize).wrapping_sub(3000);
            actions.get(idx).filter(|a| !a.is_empty()).cloned()
        };
        let _ = tx.send(selected);
    });
    if scheduled.is_err() {
        return None;
    }
    rx.await.ok().flatten()
}

/// Generic native menu with nested submenus (bookmark folders, overflow lists).
pub async fn show_tree_menu(app: AppHandle, label: String, x_css: f64, y_css: f64, nodes: Vec<super::MenuNode>) -> Option<String> {
    track_menu(app, label, x_css, y_css, nodes).await
}

/// True when the top-level window under a screen point (CSS px of this window) is the primary
/// MoonBrowser window (title exactly "MoonBrowser") and not the calling window itself.
pub fn primary_window_at(app: &AppHandle, label: &str, x_css: f64, y_css: f64) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, GetWindowTextW, WindowFromPoint, GA_ROOT};
    let Some(win) = app.get_webview_window(label).or_else(|| app.get_webview_window("main")) else {
        return false;
    };
    let Ok(raw) = win.hwnd() else {
        return false;
    };
    let own = HWND(raw.0 as *mut core::ffi::c_void);
    let scale = hwnd_scale_factor(own);
    let pt = POINT {
        x: (x_css * scale).round() as i32,
        y: (y_css * scale).round() as i32,
    };
    unsafe {
        let h = WindowFromPoint(pt);
        if h.0.is_null() {
            return false;
        }
        let root = GetAncestor(h, GA_ROOT);
        if root.0.is_null() || root == own {
            return false;
        }
        let mut buf = [0u16; 64];
        let n = GetWindowTextW(root, &mut buf);
        n > 0 && String::from_utf16_lossy(&buf[..n as usize]) == "MoonBrowser"
    }
}

pub async fn show_moon_menu(app: AppHandle, label: String, x_css: f64, y_css: f64) -> Option<String> {
    let nodes = super::entries_to_nodes(super::moon_menu_entries(&app));
    track_menu(app, label, x_css, y_css, nodes).await
}

/// Show native dark Win32 context menu when right-clicking a tab (floats cleanly above WebView2).
#[allow(clippy::too_many_arguments)]
pub async fn show_tab_context_menu(
    app: AppHandle,
    label: String,
    x_css: f64,
    y_css: f64,
    is_pinned: bool,
    is_muted: bool,
    has_group: bool,
    is_split: bool,
    can_detach: bool,
    is_hub: bool,
) -> Option<String> {
    let nodes = super::entries_to_nodes(super::tab_menu_entries(&app, is_pinned, is_muted, has_group, is_split, can_detach, is_hub));
    track_menu(app, label, x_css, y_css, nodes).await
}
}

#[cfg(not(target_os = "windows"))]
mod imp {
    use std::cell::RefCell;
    use std::rc::Rc;
    use tauri::{AppHandle, Manager};

    #[derive(Debug, Clone, Copy)]
    pub struct CssRect {
        pub left: f64,
        pub top: f64,
        pub right: f64,
        pub bottom: f64,
    }

    pub fn update_chrome_metrics(
        _app: &AppHandle,
        _tab_bar_height_css: f64,
        _max_btn: Option<CssRect>,
    ) {
    }

    pub fn win_minimize(app: &AppHandle) {
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.minimize();
        }
    }

    pub fn win_toggle_maximize(app: &AppHandle) {
        if let Some(win) = app.get_webview_window("main") {
            if win.is_maximized().unwrap_or(false) {
                let _ = win.unmaximize();
            } else {
                let _ = win.maximize();
            }
        }
    }

    pub fn win_is_maximized(app: &AppHandle) -> bool {
        app.get_webview_window("main")
            .and_then(|w| w.is_maximized().ok())
            .unwrap_or(false)
    }

    pub fn win_start_dragging(app: &AppHandle) {
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.start_dragging();
        }
    }

    pub fn win_show_system_menu_css(_app: &AppHandle, _x_css: f64, _y_css: f64) {}

    #[cfg(target_os = "linux")]
    fn popup_gtk_menu(
        app: AppHandle,
        items: Vec<super::MenuEntry>,
    ) -> tokio::sync::oneshot::Receiver<Option<String>> {
        popup_gtk_tree(app, super::entries_to_nodes(items))
    }

    #[cfg(target_os = "linux")]
    fn fill_gtk_menu(
        menu: &gtk::Menu,
        nodes: &[super::MenuNode],
        tx_cell: &Rc<RefCell<Option<tokio::sync::oneshot::Sender<Option<String>>>>>,
    ) {
        use gtk::prelude::*;
        for n in nodes {
            if n.separator {
                menu.append(&gtk::SeparatorMenuItem::new());
                continue;
            }
            let mi = gtk::MenuItem::with_label(&n.label);
            if !n.children.is_empty() {
                let sub = gtk::Menu::new();
                fill_gtk_menu(&sub, &n.children, tx_cell);
                mi.set_submenu(Some(&sub));
            } else {
                let tx_act = tx_cell.clone();
                let act_str = n.action.clone();
                mi.connect_activate(move |_| {
                    if act_str.is_empty() {
                        return;
                    }
                    if let Some(sender) = tx_act.borrow_mut().take() {
                        let _ = sender.send(Some(act_str.clone()));
                    }
                });
            }
            menu.append(&mi);
        }
    }

    #[cfg(target_os = "linux")]
    fn popup_gtk_tree(
        app: AppHandle,
        nodes: Vec<super::MenuNode>,
    ) -> tokio::sync::oneshot::Receiver<Option<String>> {
        use gtk::prelude::*;

        let (tx, rx) = tokio::sync::oneshot::channel::<Option<String>>();

        let _ = app.run_on_main_thread(move || {
            let tx_cell: Rc<RefCell<Option<tokio::sync::oneshot::Sender<Option<String>>>>> =
                Rc::new(RefCell::new(Some(tx)));
            let menu = gtk::Menu::new();
            fill_gtk_menu(&menu, &nodes, &tx_cell);
            let tx_cancel = tx_cell.clone();
            menu.connect_deactivate(move |_| {
                let tx_d = tx_cancel.clone();
                gtk::glib::idle_add_local_once(move || {
                    if let Some(sender) = tx_d.borrow_mut().take() {
                        let _ = sender.send(None);
                    }
                });
            });
            menu.show_all();
            menu.popup_at_pointer(None);
        });
        rx
    }

    pub async fn show_tree_menu(app: AppHandle, _label: String, _x_css: f64, _y_css: f64, nodes: Vec<super::MenuNode>) -> Option<String> {
        #[cfg(target_os = "linux")]
        {
            return popup_gtk_tree(app, nodes).await.ok().flatten();
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (app, nodes);
            None
        }
    }

    pub fn primary_window_at(_app: &AppHandle, _label: &str, _x_css: f64, _y_css: f64) -> bool {
        false
    }

    pub async fn show_moon_menu(app: AppHandle, _label: String, _x_css: f64, _y_css: f64) -> Option<String> {
        #[cfg(target_os = "linux")]
        {
            let items = super::moon_menu_entries(&app);
            return popup_gtk_menu(app, items).await.ok().flatten();
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = app;
            None
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn show_tab_context_menu(
        app: AppHandle,
        _label: String,
        _x_css: f64,
        _y_css: f64,
        is_pinned: bool,
        is_muted: bool,
        has_group: bool,
        is_split: bool,
        can_detach: bool,
        is_hub: bool,
    ) -> Option<String> {
        #[cfg(target_os = "linux")]
        {
            let items = super::tab_menu_entries(&app, is_pinned, is_muted, has_group, is_split, can_detach, is_hub);
            return popup_gtk_menu(app, items).await.ok().flatten();
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (app, is_pinned, is_muted, has_group, is_split, can_detach, is_hub);
            None
        }
    }
}

// --- Menu contents shared by Windows and Linux (labels in the UI language) ---

/// One menu row: Some((label, action)) or None for a separator.
pub type MenuEntry = Option<(String, &'static str)>;

fn ui_lang(app: &tauri::AppHandle) -> String {
    use tauri::Manager;
    app.try_state::<std::sync::Arc<crate::SharedState>>()
        .map(|s| s.settings.lock().unwrap().ui_language.clone())
        .unwrap_or_else(|| "en".to_string())
}

fn t(lang: &str, en: &str, tr: &str) -> String {
    crate::i18n::menu_label(lang, en, tr)
}

/// A native menu row from the UI: a leaf (action), a submenu (children) or a separator.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct MenuNode {
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub action: String,
    #[serde(default)]
    pub children: Vec<MenuNode>,
    #[serde(default)]
    pub separator: bool,
}

pub fn entries_to_nodes(entries: Vec<MenuEntry>) -> Vec<MenuNode> {
    entries
        .into_iter()
        .map(|e| match e {
            None => MenuNode { label: String::new(), action: String::new(), children: Vec::new(), separator: true },
            Some((label, action)) => MenuNode { label, action: action.to_string(), children: Vec::new(), separator: false },
        })
        .collect()
}

pub fn moon_menu_entries(app: &tauri::AppHandle) -> Vec<MenuEntry> {
    use tauri::Manager;
    let lang = ui_lang(app);
    let l = lang.as_str();
    let (ghost, mods) = app
        .try_state::<std::sync::Arc<crate::SharedState>>()
        .map(|s| (s.is_ghost_window, s.settings.lock().unwrap().enabled_mods.clone()))
        .unwrap_or((false, Vec::new()));
    let key = |k: &str| if cfg!(target_os = "windows") { format!("\t{}", k) } else { format!(" ({})", k) };
    let mut v: Vec<MenuEntry> = vec![
        Some((format!("{}{}", t(l, "New Tab", "Yeni Sekme"), key("Ctrl+T")), "new_tab")),
        Some((format!("{}{}", t(l, "New Private Tab", "Yeni Gizli Sekme"), key("Ctrl+Shift+N")), "new_incognito")),
        Some((format!("{}{}", t(l, "New Ghost Window (Tor)", "Yeni Hayalet Pencere (Tor)"), key("Ctrl+Shift+G")), "new_ghost")),
        Some((format!("{}{}", t(l, "Reopen Closed Tab", "Kapatılan Sekmeyi Geri Aç"), key("Ctrl+Shift+T")), "reopen_closed")),
        Some((format!("{}{}", t(l, "Quick Search / Commands", "Hızlı Arama / Komutlar"), key("Ctrl+K")), "cmd_palette")),
        None,
        Some((t(l, "Toggle Split Screen", "Bölünmüş Ekranı Aç/Kapat"), "split_screen")),
        Some((t(l, "Toggle Vertical Tabs", "Dikey Sekmeleri Aç/Kapat"), "vertical_tabs")),
        Some((t(l, "Moon Control (RAM / CPU)", "Moon Kontrol (RAM / CPU)"), "moon_control")),
        None,
        Some((t(l, "Reader Mode", "Okuma Modu"), "reader_mode")),
    ];
    if cfg!(target_os = "windows") {
        v.push(Some((t(l, "Screenshot (Visible Area)", "Ekran Görüntüsü (Görünen Alan)"), "shot_visible")));
        v.push(Some((t(l, "Screenshot (Full Page)", "Ekran Görüntüsü (Tam Sayfa)"), "shot_full")));
    }
    v.extend([
        Some((t(l, "Translate Page", "Sayfayı Çevir"), "translate")),
        Some((t(l, "QR Code for This Page", "Bu Sayfa için QR Kod"), "qr_code")),
        Some((format!("{}{}", t(l, "Print / Save as PDF", "Yazdır / PDF Olarak Kaydet"), key("Ctrl+P")), "print_pdf")),
        None,
        Some((t(l, "Bookmarks", "Yer İmleri"), "bookmarks")),
        Some((format!("{}{}", t(l, "History", "Geçmiş"), key("Ctrl+H")), "history")),
        Some((format!("{}{}", t(l, "Downloads", "İndirilenler"), key("Ctrl+J")), "downloads")),
        Some((t(l, "Password Vault", "Şifre Kasası"), "vault")),
    ]);
    if cfg!(target_os = "windows") && !ghost {
        v.push(Some((t(l, "Extensions", "Uzantılar"), "extensions")));
    }
    v.push(None);
    if !ghost {
        v.push(Some((
            format!("{}{}", t(l, "Gaming Hub", "Oyun Merkezi"), if mods.iter().any(|m| m == "gaming") { " \u{2713}" } else { "" }),
            "gaming_hub",
        )));
        v.push(Some((
            format!("{}{}", t(l, "AI Hub", "Yapay Zekâ Merkezi"), if mods.iter().any(|m| m == "ai") { " \u{2713}" } else { "" }),
            "ai_hub",
        )));
        v.push(Some((t(l, "What's New", "Yenilikler"), "whats_new")));
        v.push(None);
    }
    v.extend([
        Some((t(l, "Sleep Inactive Tabs", "Etkin Olmayan Sekmeleri Uyut"), "sleep_tabs")),
        Some((t(l, "Settings", "Ayarlar"), "settings")),
        None,
        Some((format!("{}{}", t(l, "Exit MoonBrowser", "MoonBrowser'dan Çık"), key("Alt+F4")), "exit")),
    ]);
    v
}

pub fn tab_menu_entries(
    app: &tauri::AppHandle,
    is_pinned: bool,
    is_muted: bool,
    has_group: bool,
    is_split: bool,
    can_detach: bool,
    is_hub: bool,
) -> Vec<MenuEntry> {
    let lang = ui_lang(app);
    let l = lang.as_str();
    if is_hub {
        return vec![Some((t(l, "Disable in Settings", "Ayarlardan Kapat"), "open_settings_hubs"))];
    }
    let mut v: Vec<MenuEntry> = vec![
        Some((if is_pinned { t(l, "Unpin Tab", "Sekmenin Sabitlemesini Kaldır") } else { t(l, "Pin Tab", "Sekmeyi Sabitle") }, "pin")),
        Some((if is_muted { t(l, "Unmute Tab", "Sekmenin Sesini Aç") } else { t(l, "Mute Tab", "Sekmenin Sesini Kapat") }, "mute")),
        Some((if is_split { t(l, "Exit Split View", "Bölünmüş Görünümden Çık") } else { t(l, "Open in Split View", "Bölünmüş Görünümde Aç") }, "split")),
        Some((t(l, "Duplicate Tab", "Sekmeyi Çoğalt"), "duplicate")),
    ];
    if can_detach {
        v.push(Some((t(l, "Move Tab to New Window", "Sekmeyi Yeni Pencereye Taşı"), "detach")));
    }
    v.extend([
        None,
        Some((t(l, "Add to Purple Cluster", "Mor Kümeye Ekle"), "group:purple")),
        Some((t(l, "Add to Red Cluster", "Kırmızı Kümeye Ekle"), "group:red")),
        Some((t(l, "Add to Teal Cluster", "Turkuaz Kümeye Ekle"), "group:teal")),
        Some((t(l, "Add to Amber Cluster", "Kehribar Kümeye Ekle"), "group:amber")),
    ]);
    if has_group {
        v.push(Some((t(l, "Remove from Cluster", "Kümeden Çıkar"), "group:none")));
    }
    v.push(None);
    v.push(Some((t(l, "Sleep Tab", "Sekmeyi Uyut"), "sleep")));
    v.push(Some((t(l, "Close Tab", "Sekmeyi Kapat"), "close")));
    v.push(Some((t(l, "Close Other Tabs", "Diğer Sekmeleri Kapat"), "close_others")));
    v.push(Some((t(l, "Close Tabs to the Right", "Sağdaki Sekmeleri Kapat"), "close_right")));
    v
}

pub use imp::{
    primary_window_at, show_moon_menu, show_tab_context_menu, show_tree_menu, update_chrome_metrics, win_is_maximized, win_minimize,
    win_show_system_menu_css, win_start_dragging, win_toggle_maximize, CssRect,
};
#[cfg(target_os = "windows")]
pub use imp::{
    apply_dwm_window_style, enable_dark_uxtheme, hwnd_scale_factor, install_window_chrome_hooks,
    refresh_child_subclasses, set_fullscreen_mode, MaxBtnHoverPayload,
};
