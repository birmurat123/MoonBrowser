use base64::Engine as _;
use serde::Serialize;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    CreateCoreWebView2EnvironmentWithOptions,
    ICoreWebView2, ICoreWebView2Controller, ICoreWebView2Controller2, ICoreWebView2Deferral, ICoreWebView2Frame2, ICoreWebView2Frame7,
    ICoreWebView2DevToolsProtocolEventReceiver,
    ICoreWebView2DownloadOperation, ICoreWebView2DownloadStartingEventArgs, ICoreWebView2Environment, ICoreWebView2Environment10,
    ICoreWebView2Environment2, ICoreWebView2EnvironmentOptions, ICoreWebView2Profile3, ICoreWebView2Profile7, ICoreWebView2Settings2,
    ICoreWebView2Settings4, ICoreWebView2Settings8, ICoreWebView2Settings9,
    ICoreWebView2WebResourceRequestedEventArgs, ICoreWebView2NewWindowRequestedEventArgs, ICoreWebView2_13, ICoreWebView2_16,
    ICoreWebView2_19, ICoreWebView2_2, ICoreWebView2_3, ICoreWebView2_4, ICoreWebView2_7,
    ICoreWebView2_8, ICoreWebView2_9, ICoreWebView2_11,
    COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_AUDIO, COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_IMAGE,
    COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_PAGE, COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_VIDEO,
    COREWEBVIEW2_COLOR, COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED,
    COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS, COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED,
    COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN, COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN,
    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ, COREWEBVIEW2_PERMISSION_STATE_DENY,
    COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER,
    COREWEBVIEW2_PROCESS_FAILED_KIND, COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
    COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED,
    COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
    COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE,
    COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_CSP_VIOLATION_REPORT,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_EVENT_SOURCE,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MANIFEST,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_OTHER,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SIGNED_EXCHANGE, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_TEXT_TRACK, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST,
};
use webview2_com::{
    take_pwstr, AcceleratorKeyPressedEventHandler, CoreWebView2EnvironmentOptions,
    AddScriptToExecuteOnDocumentCreatedCompletedHandler, BytesReceivedChangedEventHandler,
    CallDevToolsProtocolMethodCompletedHandler, ContainsFullScreenElementChangedEventHandler,
    DevToolsProtocolEventReceivedEventHandler,
    CreateCoreWebView2ControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler,
    DocumentTitleChangedEventHandler, DownloadStartingEventHandler, FrameChildFrameCreatedEventHandler, FrameCreatedEventHandler,
    IsDefaultDownloadDialogOpenChangedEventHandler,
    FrameWebMessageReceivedEventHandler, HistoryChangedEventHandler,
    IsDocumentPlayingAudioChangedEventHandler, IsMutedChangedEventHandler,
    NavigationCompletedEventHandler, NavigationStartingEventHandler,
    NewWindowRequestedEventHandler, ProfileAddBrowserExtensionCompletedHandler, ProfileGetBrowserExtensionsCompletedHandler, BrowserExtensionEnableCompletedHandler, BrowserExtensionRemoveCompletedHandler, ContextMenuRequestedEventHandler, PermissionRequestedEventHandler, PrintToPdfCompletedHandler,
    ProcessFailedEventHandler,
    SourceChangedEventHandler,
    StateChangedEventHandler, TrySuspendCompletedHandler, ExecuteScriptCompletedHandler, WebMessageReceivedEventHandler,
    WebResourceRequestedEventHandler, WindowCloseRequestedEventHandler,
};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, GetKeyState, VK_CONTROL, VK_MBUTTON, VK_MENU, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, FindWindowExW, GetClientRect, GetWindowLongPtrW,
    GetWindowPlacement, GetWindowRect, IsZoomed, RegisterClassExW, SetWindowLongPtrW,
    SetWindowPlacement, SetWindowPos, ShowWindow, CS_HREDRAW, CS_VREDRAW, GWL_EXSTYLE, GWL_STYLE,
    HWND_TOP, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE,
    SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, SW_MAXIMIZE, SW_RESTORE, WINDOWPLACEMENT,
    WINDOW_EX_STYLE, WNDCLASSEXW, WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS,
    WS_EX_CLIENTEDGE, WS_EX_DLGMODALFRAME, WS_EX_STATICEDGE, WS_EX_WINDOWEDGE, WS_MAXIMIZE,
    WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_SYSMENU, WS_THICKFRAME, WS_VISIBLE,
};
use windows_core::{w, Interface, BOOL, HSTRING, PWSTR};

use crate::privacy::{sanitize_navigation_url, trim_cross_origin_referer, BlockCategory};
use crate::scripts::{
    build_autofill_js, build_cosmetic_inject_js, build_custom_cosmetic_inject_js,
    build_document_start_script_with_extras, build_element_picker_js, build_find_in_page_js,
    build_force_dark_js, build_reader_mode_js, ScriptExtras, HOVER_CONVERTER_SCRIPT,
    PASSWORD_MANAGER_SCRIPT, TRIGGER_PIP_JS,
};
use crate::state::{
    extract_host, is_blocked_navigation_scheme, unix_now, DownloadItem, LayoutInsets,
};
use crate::SharedState;

struct TabController {
    controller: ICoreWebView2Controller,
    webview: ICoreWebView2,
    init_script_id: Option<String>,
    /// `audio_route.js` is registered on its own: it must stay in place at all times.
    audio_script_id: Option<String>,
    incognito: bool,
    /// Per-WebView secret for the middle-click bridge; never shared with other tabs.
    middle_token: String,
    /// Per-WebView secret for `audio_route.js`.
    audio_token: String,
}

#[derive(Clone)]
struct SavedWindowState {
    style: isize,
    ex_style: isize,
    was_maximized: bool,
    rect: RECT,
    placement: WINDOWPLACEMENT,
}

#[derive(Default)]
struct WebViewHost {
    main_hwnd: Option<HWND>,
    tab_host_hwnd: Option<HWND>,
    env: Option<ICoreWebView2Environment>,
    container_envs: HashMap<String, ICoreWebView2Environment>,
    container_fallbacks: std::collections::HashSet<String>,
    container_retries: std::collections::HashSet<String>,
    pending_container_envs: HashMap<String, Vec<(AppHandle, Arc<SharedState>, String, String, bool)>>,
    chrome_webview: Option<ICoreWebView2>,
    tabs: HashMap<String, TabController>,
    pending_create: HashMap<String, String>, // tab_id -> target URL while creating/registering init script
    deferred_creates: Vec<(AppHandle, Arc<SharedState>, String, String, bool)>, // queued if activate_tab runs before host.env is ready
    pending_ghost_navs: HashMap<String, String>, // tab_id -> target URL queued while Tor bootstraps (fail-closed)
    pending_deferrals: HashMap<u64, (ICoreWebView2WebResourceRequestedEventArgs, ICoreWebView2Deferral)>,
    next_deferral_id: u64,
    // tab_id -> deferred window.open() request: the new tab's WebView is handed back via
    // SetNewWindow so `window.opener` survives (OAuth / sign-in popups rely on it).
    pending_popups: HashMap<String, (ICoreWebView2NewWindowRequestedEventArgs, ICoreWebView2Deferral)>,
    downloads: HashMap<String, ICoreWebView2DownloadOperation>,
    // key -> download waiting for the user's "Save as" choice
    pending_dl_asks: HashMap<
        String,
        (ICoreWebView2DownloadStartingEventArgs, ICoreWebView2Deferral, ICoreWebView2DownloadOperation, String, String),
    >,
    active_tab_id: Option<String>,
    secondary_tab_id: Option<String>,
    active_is_ntp: bool,
    /// The window is completely hidden behind other windows: pages stay loaded but are not drawn.
    covered: bool,
    insets: LayoutInsets,
    scale_factor: f64,
    html_fullscreen_tab_id: Option<String>,
    browser_fullscreen: bool,
    saved_window_state: Option<SavedWindowState>,
    devtools: DevToolsSession,
}

#[derive(Default)]
struct DevToolsSession {
    open: bool,
    attached_tab_id: Option<String>,
    panel_tab: String,
    width_px: u32,
    event_tokens: Vec<(ICoreWebView2DevToolsProtocolEventReceiver, i64)>,
}

impl WebViewHost {
    fn is_fullscreen(&self) -> bool {
        self.browser_fullscreen || self.html_fullscreen_tab_id.is_some()
    }
}

thread_local! {
    static HOST: RefCell<WebViewHost> = RefCell::new(WebViewHost {
        scale_factor: 1.0,
        ..Default::default()
    });
}

#[derive(Debug, Clone, Serialize)]
pub struct HttpsWarningEvent {
    pub tab_id: String,
    pub url: String,
    pub host: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DangerousDownloadWarningEvent {
    pub tab_id: String,
    pub url: String,
    pub filename: String,
    pub host: String,
}

/// Sanitize a download filename: strips path traversal, control/null bytes, Unicode BiDi/RLO
/// extension-spoofing characters (e.g., U+202E), invalid Windows characters, and reserved names.
pub fn sanitize_download_filename(raw: &str) -> String {
    crate::audit_hardening::sanitize_download_filename_strict(raw)
}

fn sandboxed_download_path(filename: &str, base: &std::path::Path) -> Option<std::path::PathBuf> {
    let _ = std::fs::create_dir_all(base);
    let safe_name = sanitize_download_filename(filename);
    let mut candidate = base.join(&safe_name);
    if candidate.parent() != Some(base) {
        return None;
    }
    if !candidate.exists() {
        return Some(candidate);
    }
    let p = std::path::Path::new(&safe_name);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("download");
    let ext = p.extension().and_then(|e| e.to_str());
    for i in 1..=999 {
        let alt = match ext {
            Some(e) if !e.is_empty() => format!("{} ({}).{}", stem, i, e),
            _ => format!("{} ({})", stem, i),
        };
        candidate = base.join(alt);
        if !candidate.exists() {
            return Some(candidate);
        }
    }
    Some(base.join(format!("{}_{}", uuid::Uuid::new_v4(), safe_name)))
}

/// Close WebView2's built-in Downloads flyout if it is open (MoonBrowser shows its own UI).
fn close_default_download_dialog(wv: Option<&ICoreWebView2>) {
    let Some(wv) = wv else { return };
    unsafe {
        if let Ok(wv9) = wv.cast::<ICoreWebView2_9>() {
            let mut open = BOOL::default();
            if wv9.IsDefaultDownloadDialogOpen(&mut open).is_ok() && open.as_bool() {
                let _ = wv9.CloseDefaultDownloadDialog();
            }
        }
    }
}

/// Track a started WebView2 download (record, progress, state) after its save path is decided.
#[allow(clippy::too_many_arguments)]
fn register_webview2_download(
    app: &AppHandle,
    state: &Arc<SharedState>,
    op: &ICoreWebView2DownloadOperation,
    url: String,
    filename: String,
    path: String,
    user_chosen: bool,
) {
    unsafe {
    let mut total = 0i64;
    let _ = op.TotalBytesToReceive(&mut total);
    let dl_id = uuid::Uuid::new_v4().to_string();

    HOST.with(|h| {
        h.borrow_mut().downloads.insert(dl_id.clone(), op.clone());
    });
    note_download_started();

    let item = DownloadItem {
        id: dl_id.clone(),
        filename,
        path,
        url,
        bytes_received: 0,
        total_bytes: total,
        state: "in_progress".to_string(),
        can_resume: false,
        paused: false,
        started_at: unix_now(),
        user_chosen,
    };
    {
        let mut dls = state.downloads.lock().unwrap();
        dls.insert(0, item);
    }
    let _ = app.emit("downloads-changed", ());

    let dl_id_p = dl_id.clone();
    let state_p = state.clone();
    let app_p = app.clone();
    let mut t1 = 0i64;
    let last_emit = std::cell::Cell::new(std::time::Instant::now() - std::time::Duration::from_secs(1));
    let bytes_handler =
        BytesReceivedChangedEventHandler::create(Box::new(move |dl_op, _| {
            if let Some(dl_op) = dl_op {
                // Throttle progress updates to ~4/s (the event can fire hundreds of times per second)
                if last_emit.get().elapsed() < std::time::Duration::from_millis(250) {
                    return Ok(());
                }
                last_emit.set(std::time::Instant::now());
                let mut rec = 0i64;
                let _ = dl_op.BytesReceived(&mut rec);
                let mut tot = 0i64;
                let _ = dl_op.TotalBytesToReceive(&mut tot);
                let mut dls = state_p.downloads.lock().unwrap();
                if let Some(d) = dls.iter_mut().find(|d| d.id == dl_id_p) {
                    d.bytes_received = rec;
                    if tot > 0 {
                        d.total_bytes = tot;
                    }
                }
                drop(dls);
                let _ = app_p.emit("downloads-changed", ());
            }
            Ok(())
        }));
    let _ = op.add_BytesReceivedChanged(&bytes_handler, &mut t1);

    let dl_id_s = dl_id.clone();
    let state_s = state.clone();
    let app_s = app.clone();
    let mut t2 = 0i64;
    let state_handler =
        StateChangedEventHandler::create(Box::new(move |dl_op, _| {
            if let Some(dl_op) = dl_op {
                let mut st = COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS;
                let _ = dl_op.State(&mut st);
                let mut can_res = BOOL::default();
                let _ = dl_op.CanResume(&mut can_res);
                let state_str = if st == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED {
                    HOST.with(|h| {
                        h.borrow_mut().downloads.remove(&dl_id_s);
                    });
                    "completed"
                } else if st == COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED {
                    if can_res.as_bool() {
                        "paused"
                    } else {
                        "interrupted"
                    }
                } else {
                    "in_progress"
                };
                let mut dls = state_s.downloads.lock().unwrap();
                if let Some(d) = dls.iter_mut().find(|d| d.id == dl_id_s) {
                    if d.state != "cancelled" {
                        d.state = state_str.to_string();
                        d.can_resume = can_res.as_bool();
                        d.paused = state_str == "paused";
                    }
                }
                drop(dls);
                if state_str != "in_progress" {
                    state_s.save_downloads();
                }
                let _ = app_s.emit("downloads-changed", ());
            }
            Ok(())
        }));
    let _ = op.add_StateChanged(&state_handler, &mut t2);
    }

    // WebView2 does not reliably deliver BytesReceivedChanged / StateChanged for every download,
    // which left the Downloads UI at "0% - 0 B" while the file kept growing (and finished
    // downloads stuck on "Downloading"). Poll the live operations on the UI thread instead.
    start_download_progress_poller(app, state);
}

/// How often active downloads are re-read from their WebView2 operation.
const DOWNLOAD_POLL_MS: u64 = 500;

static DOWNLOADS_ACTIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static DOWNLOAD_PARK: (std::sync::Mutex<()>, std::sync::Condvar) =
    (std::sync::Mutex::new(()), std::sync::Condvar::new());

fn note_download_started() {
    let _guard = DOWNLOAD_PARK.0.lock().unwrap_or_else(|e| e.into_inner());
    DOWNLOADS_ACTIVE.store(true, std::sync::atomic::Ordering::SeqCst);
    DOWNLOAD_PARK.1.notify_one();
}

fn park_download_poller_while_idle() {
    let mut guard = DOWNLOAD_PARK.0.lock().unwrap_or_else(|e| e.into_inner());
    while crate::download_poll_wait_ms(DOWNLOADS_ACTIVE.load(std::sync::atomic::Ordering::SeqCst)).is_none() {
        guard = DOWNLOAD_PARK.1.wait(guard).unwrap_or_else(|e| e.into_inner());
    }
}

/// Starts (once per process) a UI-thread timer that syncs active download progress and state.
fn start_download_progress_poller(app: &AppHandle, state: &Arc<SharedState>) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    let state = state.clone();
    std::thread::spawn(move || loop {
        if crate::download_poll_wait_ms(DOWNLOADS_ACTIVE.load(Ordering::SeqCst)).is_none() {
            park_download_poller_while_idle();
            continue;
        }
        std::thread::sleep(std::time::Duration::from_millis(DOWNLOAD_POLL_MS));
        if crate::download_poll_wait_ms(DOWNLOADS_ACTIVE.load(Ordering::SeqCst)).is_none() {
            continue;
        }
        let app_cb = app.clone();
        let state_cb = state.clone();
        if app
            .run_on_main_thread(move || poll_download_progress(&app_cb, &state_cb))
            .is_err()
        {
            break;
        }
    });
}

/// Pure progress/state merge used by the poller (kept separate for tests).
/// Returns true when the item changed.
fn apply_download_poll(
    d: &mut crate::state::DownloadItem,
    received: i64,
    total: i64,
    completed: bool,
    interrupted_resumable: Option<bool>,
) -> bool {
    let before = (d.bytes_received, d.total_bytes, d.state.clone(), d.paused, d.can_resume);
    if received > d.bytes_received {
        d.bytes_received = received;
    }
    if total > 0 {
        d.total_bytes = total;
    }
    if d.state != "cancelled" {
        if completed {
            d.state = "completed".to_string();
            d.paused = false;
            d.can_resume = false;
            if d.total_bytes > 0 {
                d.bytes_received = d.bytes_received.max(d.total_bytes);
            }
        } else if let Some(can_resume) = interrupted_resumable {
            let st = if can_resume { "paused" } else { "interrupted" };
            d.state = st.to_string();
            d.paused = can_resume;
            d.can_resume = can_resume;
        } else if d.state == "paused" || d.state == "interrupted" {
            // The operation is in progress again (resumed).
            d.state = "in_progress".to_string();
            d.paused = false;
        }
    }
    before != (d.bytes_received, d.total_bytes, d.state.clone(), d.paused, d.can_resume)
}

/// UI thread: read BytesReceived / TotalBytesToReceive / State from every tracked download.
fn poll_download_progress(app: &AppHandle, state: &Arc<SharedState>) {
    let ops: Vec<(String, ICoreWebView2DownloadOperation)> =
        HOST.with(|h| h.borrow().downloads.iter().map(|(k, v)| (k.clone(), v.clone())).collect());
    if ops.is_empty() {
        return;
    }
    let mut changed = false;
    let mut finished_any = false;
    for (id, op) in ops {
        let (mut rec, mut tot) = (0i64, 0i64);
        let mut st = COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS;
        let mut can_res = BOOL::default();
        unsafe {
            let _ = op.BytesReceived(&mut rec);
            let _ = op.TotalBytesToReceive(&mut tot);
            let _ = op.State(&mut st);
            let _ = op.CanResume(&mut can_res);
        }
        let completed = st == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED;
        let interrupted = if st == COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED {
            Some(can_res.as_bool())
        } else {
            None
        };
        let mut dls = state.downloads.lock().unwrap();
        if let Some(d) = dls.iter_mut().find(|d| d.id == id) {
            // Fallback: if the operation reports no bytes yet, use the bytes written to disk.
            if rec <= 0 && !completed {
                if let Ok(meta) = std::fs::metadata(&d.path) {
                    let len = meta.len() as i64;
                    rec = len;
                }
            }
            if apply_download_poll(d, rec, tot, completed, interrupted) {
                changed = true;
            }
            if completed && d.state == "completed" {
                finished_any = true;
            }
        }
        drop(dls);
        if completed {
            HOST.with(|h| {
                h.borrow_mut().downloads.remove(&id);
            });
        }
    }
    if finished_any {
        state.save_downloads();
    }
    if changed {
        let _ = app.emit("downloads-changed", ());
    }
    let still_active = HOST.with(|h| !h.borrow().downloads.is_empty());
    DOWNLOADS_ACTIVE.store(still_active, std::sync::atomic::Ordering::SeqCst);
}

fn emit_tabs_changed_throttled(app: &AppHandle) {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let now = Instant::now();
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if last.map(|t| now.duration_since(t) >= Duration::from_millis(300)).unwrap_or(true) {
        *last = Some(now);
        let _ = app.emit("tabs-changed", ());
    }
}

#[cfg(test)]
mod download_poll_tests {
    use super::apply_download_poll;
    use crate::state::DownloadItem;

    fn item() -> DownloadItem {
        DownloadItem {
            id: "a".into(),
            filename: "f.rar".into(),
            path: "C:\\f.rar".into(),
            url: "https://example.com/f.rar".into(),
            bytes_received: 0,
            total_bytes: 10_921_690_122,
            state: "in_progress".into(),
            can_resume: false,
            paused: false,
            started_at: 0,
            user_chosen: false,
        }
    }

    #[test]
    fn progress_updates_and_never_goes_backwards() {
        let mut d = item();
        assert!(apply_download_poll(&mut d, 1_960_000_000, 10_921_690_122, false, None));
        assert_eq!(d.bytes_received, 1_960_000_000);
        assert!(!apply_download_poll(&mut d, 5, 10_921_690_122, false, None));
        assert_eq!(d.bytes_received, 1_960_000_000);
    }

    #[test]
    fn completion_marks_done_and_fills_bytes() {
        let mut d = item();
        assert!(apply_download_poll(&mut d, 0, 10_921_690_122, true, None));
        assert_eq!(d.state, "completed");
        assert_eq!(d.bytes_received, 10_921_690_122);
    }

    #[test]
    fn cancelled_state_is_preserved() {
        let mut d = item();
        d.state = "cancelled".into();
        apply_download_poll(&mut d, 10, 0, true, None);
        assert_eq!(d.state, "cancelled");
    }

    #[test]
    fn interrupted_maps_to_paused_or_interrupted() {
        let mut d = item();
        apply_download_poll(&mut d, 10, 0, false, Some(true));
        assert_eq!(d.state, "paused");
        apply_download_poll(&mut d, 10, 0, false, Some(false));
        assert_eq!(d.state, "interrupted");
    }
}

/// Complete a deferred "ask where to save" download on the UI thread.
fn finish_download_ask(
    app: &AppHandle,
    state: &Arc<SharedState>,
    key: &str,
    picked: Option<std::path::PathBuf>,
) {
    let Some((args, deferral, op, url, filename)) =
        HOST.with(|h| h.borrow_mut().pending_dl_asks.remove(key))
    else {
        return;
    };
    unsafe {
        let chosen = picked.and_then(|p| {
            let s = p.to_string_lossy().to_string();
            let leaf = p.file_name().and_then(|n| n.to_str()).map(sanitize_download_filename)?;
            let parent = p.parent()?.to_path_buf();
            if !p.is_absolute() || s.starts_with("\\\\") || s.contains('\0') || !parent.is_dir() {
                return None;
            }
            Some((parent.join(&leaf), leaf))
        });
        match chosen {
            Some((dest, leaf)) => {
                let ds = dest.to_string_lossy().to_string();
                let _ = args.SetResultFilePath(&HSTRING::from(ds.as_str()));
                let _ = args.SetHandled(true);
                let name = if leaf.is_empty() { filename } else { leaf };
                register_webview2_download(app, state, &op, url, name, ds, true);
            }
            None => {
                let _ = args.SetCancel(true);
                let _ = args.SetHandled(true);
            }
        }
        let _ = deferral.Complete();
    }
}

// --- Browser extensions (normal browsing profile only; never Private tabs or Ghost Window) ---

static EXT_SYNCED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn browsing_profile7(host: &WebViewHost) -> Option<ICoreWebView2Profile7> {
    host.tabs.values().filter(|t| !t.incognito).find_map(|t| unsafe {
        t.webview
            .cast::<ICoreWebView2_13>()
            .ok()?
            .Profile()
            .ok()?
            .cast::<ICoreWebView2Profile7>()
            .ok()
    })
}

fn ext_update_engine_id(key: &str, engine_id: &str) {
    let mut reg = crate::extensions::load_registry();
    if let Some(r) = reg.iter_mut().find(|r| r.key == key) {
        r.engine_id = engine_id.to_string();
    }
    crate::extensions::save_registry(&reg);
}

/// Load an unpacked extension folder into the browsing profile. If no normal tab is open yet,
/// it stays pending and is loaded when the first one opens.
pub fn ext_load_folder(app: &AppHandle, key: String, folder: std::path::PathBuf, enabled: bool) {
    let app_cb = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(profile) = HOST.with(|h| browsing_profile7(&h.borrow())) else {
            return;
        };
        let path = HSTRING::from(folder.as_os_str());
        let app_done = app_cb.clone();
        let handler = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |res, ext| unsafe {
            match (res, ext) {
                (Ok(()), Some(ext)) => {
                    let mut id_ptr = PWSTR::null();
                    let id = if ext.Id(&mut id_ptr).is_ok() { take_pwstr(id_ptr) } else { String::new() };
                    ext_update_engine_id(&key, &id);
                    if !enabled {
                        let h = BrowserExtensionEnableCompletedHandler::create(Box::new(|_| Ok(())));
                        let _ = ext.Enable(false, &h);
                    }
                    let _ = app_done.emit("extensions-changed", ());
                }
                _ => {
                    let _ = app_done.emit("extensions-error", "This extension could not be loaded by the browser engine.");
                }
            }
            Ok(())
        }));
        unsafe {
            if profile.AddBrowserExtension(&path, &handler).is_err() {
                let _ = app_cb.emit("extensions-error", "Extensions are not supported by this WebView2 runtime version.");
            }
        }
    });
}

/// Run `f` on the engine's extension object with this id (UI thread).
fn with_engine_extension(app: &AppHandle, engine_id: String, f: Box<dyn FnOnce(webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2BrowserExtension) + Send>) {
    let _ = app.run_on_main_thread(move || {
        let Some(profile) = HOST.with(|h| browsing_profile7(&h.borrow())) else {
            return;
        };
        let handler = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |_res, list| unsafe {
            if let Some(list) = list {
                let mut n = 0u32;
                let _ = list.Count(&mut n);
                for i in 0..n {
                    if let Ok(ext) = list.GetValueAtIndex(i) {
                        let mut id_ptr = PWSTR::null();
                        let id = if ext.Id(&mut id_ptr).is_ok() { take_pwstr(id_ptr) } else { String::new() };
                        if id == engine_id {
                            f(ext);
                            break;
                        }
                    }
                }
            }
            Ok(())
        }));
        unsafe {
            let _ = profile.GetBrowserExtensions(&handler);
        }
    });
}

pub fn ext_set_enabled(app: &AppHandle, engine_id: String, enabled: bool) {
    if engine_id.is_empty() {
        return;
    }
    with_engine_extension(
        app,
        engine_id,
        Box::new(move |ext| unsafe {
            let h = BrowserExtensionEnableCompletedHandler::create(Box::new(|_| Ok(())));
            let _ = ext.Enable(enabled, &h);
        }),
    );
}

pub fn ext_remove(app: &AppHandle, engine_id: String) {
    if engine_id.is_empty() {
        return;
    }
    with_engine_extension(
        app,
        engine_id,
        Box::new(|ext| unsafe {
            let h = BrowserExtensionRemoveCompletedHandler::create(Box::new(|_| Ok(())));
            let _ = ext.Remove(&h);
        }),
    );
}

/// Once per session, when the first normal tab exists: load pending extensions and apply the
/// on/off state from MoonBrowser's registry.
fn ext_sync_once(app: &AppHandle, state: &Arc<SharedState>) {
    if state.is_ghost_window || EXT_SYNCED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let global_on = state.settings.lock().unwrap().extensions_enabled;
    for r in crate::extensions::load_registry() {
        let on = global_on && r.enabled;
        if r.engine_id.is_empty() {
            ext_load_folder(app, r.key.clone(), crate::extensions::ext_root().join(&r.key), on);
        } else {
            ext_set_enabled(app, r.engine_id.clone(), on);
        }
    }
}

fn extract_http_origin(raw_url: &str) -> Option<String> {
    let u = url::Url::parse(raw_url).ok()?;
    if u.scheme() != "http" && u.scheme() != "https" {
        return None;
    }
    Some(u.origin().ascii_serialization())
}

pub fn is_dangerous_download_filename(filename: &str) -> bool {
    let safe = sanitize_download_filename(filename);
    let lower = safe.trim().to_lowercase();
    const DANGEROUS_EXTS: &[&str] = &[
        ".exe", ".scr", ".bat", ".cmd", ".msi", ".msix", ".appx", ".appinstaller", ".vbs",
        ".vbe", ".js", ".jse", ".ps1", ".hta", ".com", ".pif", ".cpl", ".reg", ".wsf", ".jar",
        ".lnk", ".dll", ".iso", ".img", ".vhd", ".vhdx", ".chm", ".msc", ".inf", ".scf", ".url",
        ".docm", ".xlsm", ".pptm",
    ];
    DANGEROUS_EXTS.iter().any(|ext| lower.ends_with(ext))
}

/// Apply Ghost-only native Chromium/V8 timezone (`America/New_York`) and locale (`en_US`)
/// overrides via DevTools Protocol. Affects Ghost Window tabs only; normal windows are untouched.
unsafe fn apply_ghost_cdp_tz_locale(webview: &ICoreWebView2) {
    let tz_cb = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
    let _ = webview.CallDevToolsProtocolMethod(
        w!("Emulation.setTimezoneOverride"),
        w!(r#"{"timezoneId":"America/New_York"}"#),
        &tz_cb,
    );
    let loc_cb = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
    let _ = webview.CallDevToolsProtocolMethod(
        w!("Emulation.setLocaleOverride"),
        w!(r#"{"locale":"en_US"}"#),
        &loc_cb,
    );
}

fn build_tab_init_script(state: &SharedState, middle_token: &str) -> String {
    let (fp_on, block_3p, cookie_on, strip_on, amp_on, extras) = {
        let s = state.settings.lock().unwrap();
        (
            state.is_ghost_window || (s.fingerprinting_protection && s.adblock_enabled),
            state.is_ghost_window || s.block_third_party_cookies,
            s.cookie_banners_enabled && s.adblock_enabled,
            s.strip_tracking_params,
            s.redirect_amp,
            ScriptExtras {
                block_popunders: s.block_popunders,
                youtube_adblock: s.youtube_adblock_enabled && s.adblock_enabled,
                video_pip: s.video_pip_enabled,
                password_autofill: s.password_autofill_enabled,
                cinema_dimmer: s.cinema_dimmer_enabled,
                audio_boost: s.audio_boost_enabled,
                json_formatter: s.json_formatter_enabled,
            },
        )
    };
    let disabled: Vec<String> = state
        .adblock
        .disabled_domains_snapshot()
        .into_iter()
        .collect();
    let webrtc_allowed: Vec<String> = if state.is_ghost_window {
        Vec::new()
    } else {
        state
            .webrtc_allowed_domains
            .lock()
            .unwrap()
            .iter()
            .cloned()
            .collect()
    };
    let mut script = build_document_start_script_with_extras(
        state.session_farble_seed,
        state.is_ghost_window,
        fp_on,
        block_3p,
        cookie_on,
        strip_on,
        amp_on,
        &disabled,
        &webrtc_allowed,
        extras,
    );
    script.push_str(&middle_click_script(middle_token));
    script.push_str(TRANSFER_ACTIVITY_SCRIPT);
    script
}

/// Apply the opt-in Microsoft SmartScreen setting to every open browsing tab WebView live.
/// The UI shell WebView always keeps reputation checking off, and so does every Ghost Window tab.
pub fn apply_smartscreen_setting(app: &AppHandle, state: Arc<SharedState>) {
    let on = state.settings.lock().unwrap().smartscreen_active(state.is_ghost_window);
    let _ = app.run_on_main_thread(move || {
        HOST.with(|h| {
            for tc in h.borrow().tabs.values() {
                unsafe {
                    if let Ok(settings) = tc.webview.Settings() {
                        if let Ok(s8) = settings.cast::<ICoreWebView2Settings8>() {
                            let _ = s8.SetIsReputationCheckingRequired(on);
                        }
                    }
                }
            }
        });
    });
}

/// Re-register the consolidated document-start privacy script on all live tabs (e.g. after toggling
/// per-site WebRTC, per-site Shields, or privacy settings) and reload the target tab once registered.
pub fn refresh_init_scripts(app: &AppHandle, state: Arc<SharedState>, reload_tab_id: Option<String>) {
    let _ = app.run_on_main_thread(move || {
        let targets: Vec<(String, ICoreWebView2, String)> = HOST.with(|h| {
            h.borrow()
                .tabs
                .iter()
                .map(|(id, tc)| {
                    (
                        id.clone(),
                        tc.webview.clone(),
                        build_tab_init_script(&state, &tc.middle_token),
                    )
                })
                .collect()
        });
        for (tid, wv, script_src) in targets {
            let should_reload = reload_tab_id.as_deref() == Some(tid.as_str());
            unsafe {
                let hjs = HSTRING::from(script_src.as_str());
                let tid_cb = tid.clone();
                let wv_cb = wv.clone();
                let handler = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(
                    Box::new(move |err, script_id| {
                        if err.is_ok() && !script_id.is_empty() {
                            keep_document_script(&tid_cb, &wv_cb, script_id, |tc| &mut tc.init_script_id);
                        }
                        if should_reload {
                            let _ = wv_cb.Reload();
                        }
                        Ok(())
                    }),
                );
                let _ = wv.AddScriptToExecuteOnDocumentCreated(&hjs, &handler);
            }
        }
    });
}

/// Play the given tabs on their chosen output device: pages opened from now on through the
/// document-start script, pages already open through a direct call.
pub fn apply_audio_route(app: &AppHandle, state: Arc<SharedState>, tab_ids: Vec<String>) {
    let _ = app.run_on_main_thread(move || {
        for tab_id in tab_ids {
            let Some((wv, token, _)) = audio_targets(&tab_id) else { continue };
            let src = HSTRING::from(route_script_for(&state, &tab_id, &token));
            let (state, wv_cb) = (state.clone(), wv.clone());
            let handler = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |err, script_id| {
                // On failure the old script stays, and no page is told about the new device.
                if err.is_ok() && !script_id.is_empty() {
                    keep_document_script(&tab_id, &wv_cb, script_id, |tc| &mut tc.audio_script_id);
                    switch_audio_device(&state, &tab_id);
                }
                Ok(())
            }));
            let _ = unsafe { wv.AddScriptToExecuteOnDocumentCreated(&src, &handler) };
        }
    });
}

fn route_script_for(state: &SharedState, tab_id: &str, token: &str) -> String {
    let global = state.settings.lock().unwrap().audio_output_device.clone();
    let device = crate::audio_output::effective_device_for_tab(tab_id, &global);
    crate::audio_output::build_route_script(token, &device)
}

/// Remember a tab's newly registered document-start script and only then drop the one before it, so
/// no page can start without it: unprotected, able to read device names, or posing as
/// `audio_route.js` to receive our calls. Pages that get both run only the first; for audio,
/// `switch_audio_device` brings them up to date.
fn keep_document_script(
    tab_id: &str,
    wv: &ICoreWebView2,
    script_id: String,
    slot: fn(&mut TabController) -> &mut Option<String>,
) {
    let old = HOST.with(|h| h.borrow_mut().tabs.get_mut(tab_id).and_then(|tc| slot(tc).replace(script_id)));
    if let Some(old) = old {
        let _ = unsafe { wv.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(old)) };
    }
}

thread_local! {
    /// Frames of each tab, so a page that is already open can switch its output device.
    static TAB_FRAMES: RefCell<HashMap<String, Vec<ICoreWebView2Frame2>>> = RefCell::new(HashMap::new());
}

fn remember_frame(tab_id: &str, frame: &ICoreWebView2Frame2) {
    TAB_FRAMES.with(|f| {
        let mut map = f.borrow_mut();
        let list = map.entry(tab_id.to_string()).or_default();
        list.retain(|old| {
            let mut gone = BOOL(0);
            unsafe { old.IsDestroyed(&mut gone) }.is_ok() && !gone.as_bool()
        });
        list.push(frame.clone());
    });
    // Frames inside this frame
    if let Ok(f7) = frame.cast::<ICoreWebView2Frame7>() {
        let tab_id = tab_id.to_string();
        let handler = FrameChildFrameCreatedEventHandler::create(Box::new(move |_f, args| {
            let child = args.and_then(|a| unsafe { a.Frame() }.ok());
            if let Some(child) = child.and_then(|c| c.cast::<ICoreWebView2Frame2>().ok()) {
                remember_frame(&tab_id, &child);
            }
            Ok(())
        }));
        let mut tok = 0i64;
        let _ = unsafe { f7.add_FrameCreated(&handler, &mut tok) };
    }
}

/// The tab's page, its `audio_route.js` token and all its frames.
fn audio_targets(tab_id: &str) -> Option<(ICoreWebView2, String, Vec<ICoreWebView2Frame2>)> {
    let (wv, token) = HOST.with(|h| {
        h.borrow().tabs.get(tab_id).map(|tc| (tc.webview.clone(), tc.audio_token.clone()))
    })?;
    let frames = TAB_FRAMES.with(|f| f.borrow().get(tab_id).cloned().unwrap_or_default());
    Some((wv, token, frames))
}

fn switch_audio_device(state: &SharedState, tab_id: &str) {
    let Some((wv, token, frames)) = audio_targets(tab_id) else { return };
    let global = state.settings.lock().unwrap().audio_output_device.clone();
    let device = crate::audio_output::effective_device_for_tab(tab_id, &global);
    let js = HSTRING::from(crate::audio_output::build_route_call(&token, Some(&device)));
    unsafe {
        let _ = wv.ExecuteScript(&js, None);
        for frame in frames {
            let _ = frame.ExecuteScript(&js, None);
        }
    }
}

/// What became of the tab's chosen output device (see `combine_route_states`).
pub async fn audio_route_state(app: &AppHandle, tab_id: String) -> &'static str {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(bool, Option<String>)>();
    let _ = app.run_on_main_thread(move || {
        let Some((wv, token, frames)) = audio_targets(&tab_id) else { return };
        let js = HSTRING::from(crate::audio_output::build_route_call(&token, None));
        let report = |is_page: bool| {
            let tx = tx.clone();
            ExecuteScriptCompletedHandler::create(Box::new(move |err, json| {
                // A page without our script answers null: it cannot be switched.
                let state = err.ok().map(|_| serde_json::from_str(&json).unwrap_or_else(|_| "blocked-quiet".to_string()));
                let _ = tx.send((is_page, state));
                Ok(())
            }))
        };
        unsafe {
            let _ = wv.ExecuteScript(&js, &report(true));
            for frame in frames {
                let _ = frame.ExecuteScript(&js, &report(false));
            }
        }
    });
    let (mut page, mut in_frames) = (None, Vec::new());
    // Suspended or frozen frames never answer, so do not wait for them for long.
    let _ = tokio::time::timeout(std::time::Duration::from_millis(400), async {
        while let Some((is_page, state)) = rx.recv().await {
            if is_page {
                page = state;
            } else {
                in_frames.extend(state);
            }
        }
    })
    .await;
    crate::audio_output::combine_route_states(page.as_deref(), &in_frames)
}

#[derive(Debug, Clone, Serialize)]
pub struct SavePasswordPromptEvent {
    pub origin: String,
    pub domain: String,
    pub username: String,
    pub password: String,
}

static REGISTER_HOST_CLASS: std::sync::Once = std::sync::Once::new();

unsafe extern "system" fn tab_host_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe fn ensure_tab_host_window(main_hwnd: HWND, initial_rect: RECT) -> Option<HWND> {
    let hinstance = GetModuleHandleW(None).ok()?;
    let class_name = w!("MoonBrowserTabHost");

    REGISTER_HOST_CLASS.call_once(|| {
        let bg_brush = CreateSolidBrush(COLORREF(0x0017_0F0D));
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(tab_host_wnd_proc),
            hInstance: hinstance.into(),
            hbrBackground: bg_brush,
            lpszClassName: class_name,
            ..Default::default()
        };
        let _ = RegisterClassExW(&wc);
    });

    let main_style = GetWindowLongPtrW(main_hwnd, GWL_STYLE);
    if (main_style & WS_CLIPCHILDREN.0 as isize) == 0 {
        SetWindowLongPtrW(main_hwnd, GWL_STYLE, main_style | WS_CLIPCHILDREN.0 as isize);
    }

    if let Ok(wry_hwnd) = FindWindowExW(Some(main_hwnd), None, w!("WRY_WEBVIEW"), None) {
        if !wry_hwnd.0.is_null() {
            let wry_style = GetWindowLongPtrW(wry_hwnd, GWL_STYLE);
            if (wry_style & WS_CLIPSIBLINGS.0 as isize) == 0 {
                SetWindowLongPtrW(
                    wry_hwnd,
                    GWL_STYLE,
                    wry_style | WS_CLIPSIBLINGS.0 as isize | WS_CLIPCHILDREN.0 as isize,
                );
                let _ = SetWindowPos(
                    wry_hwnd,
                    None,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
        }
    }

    let width = (initial_rect.right - initial_rect.left).max(1);
    let height = (initial_rect.bottom - initial_rect.top).max(1);

    let host_hwnd = CreateWindowExW(
        WINDOW_EX_STYLE(0),
        class_name,
        w!("MoonBrowserContent"),
        WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN,
        initial_rect.left,
        initial_rect.top,
        width,
        height,
        Some(main_hwnd),
        None,
        Some(hinstance.into()),
        None,
    )
    .ok()?;

    let _ = SetWindowPos(
        host_hwnd,
        Some(HWND_TOP),
        initial_rect.left,
        initial_rect.top,
        width,
        height,
        SWP_NOACTIVATE | SWP_SHOWWINDOW,
    );

    Some(host_hwnd)
}

pub fn init_host_from_main_window(app: &AppHandle) -> Result<(), String> {
    let win = app
        .get_webview_window("main")
        .ok_or_else(|| "Main window not found".to_string())?;
    let raw_hwnd = win.hwnd().map_err(|e| format!("hwnd error: {}", e))?;
    let hwnd_val = raw_hwnd.0 as isize;
    let app_cb = app.clone();

    win.with_webview(move |wv| unsafe {
        let main_hwnd = HWND(hwnd_val as *mut core::ffi::c_void);
        let scale = crate::window_chrome::hwnd_scale_factor(main_hwnd);
        let controller = wv.controller();
        if let Ok(core) = controller.CoreWebView2() {
            if let Ok(settings) = core.Settings() {
                let _ = settings.SetIsStatusBarEnabled(false);
                let _ = settings.SetAreDefaultContextMenusEnabled(false);
                let _ = settings.SetAreHostObjectsAllowed(false);
                if let Ok(s8) = settings.cast::<ICoreWebView2Settings8>() {
                    let _ = s8.SetIsReputationCheckingRequired(false);
                }
                if let Ok(s4) = settings.cast::<ICoreWebView2Settings4>() {
                    let _ = s4.SetIsPasswordAutosaveEnabled(false);
                    let _ = s4.SetIsGeneralAutofillEnabled(false);
                }
                if let Ok(s9) = settings.cast::<ICoreWebView2Settings9>() {
                    let _ = s9.SetIsNonClientRegionSupportEnabled(true);
                }
            }
            if let Ok(core19) = core.cast::<ICoreWebView2_19>() {
                let _ = core19.SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW);
            }
            if let Ok(core2) = core.cast::<ICoreWebView2_2>() {
                if let Ok(env) = core2.Environment() {
                    let deferred = HOST.with(|h| {
                        let mut host = h.borrow_mut();
                        host.main_hwnd = Some(main_hwnd);
                        host.env = Some(env);
                        host.chrome_webview = Some(core.clone());
                        host.scale_factor = scale;
                        let init_rect = compute_rect(&host);
                        if host.tab_host_hwnd.is_none() {
                            host.tab_host_hwnd = ensure_tab_host_window(main_hwnd, init_rect);
                        }
                        apply_bounds_to_active(&host);
                        std::mem::take(&mut host.deferred_creates)
                    });
                    for (app_d, state_d, tid_d, url_d, incog_d) in deferred {
                        create_tab_controller(app_d, state_d, tid_d, url_d, incog_d);
                    }
                }
            }
        }
        let wry_hwnd = FindWindowExW(Some(main_hwnd), None, w!("WRY_WEBVIEW"), None).ok();
        crate::window_chrome::install_window_chrome_hooks(&app_cb, main_hwnd, wry_hwnd);
    })
    .map_err(|e| format!("with_webview error: {}", e))?;

    Ok(())
}

/// Move keyboard focus from a tab WebView back into the browser UI (address bar on new tab).
pub fn focus_chrome_ui(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.with_webview(|wv| unsafe {
            let _ = wv
                .controller()
                .MoveFocus(webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
        });
    }
}

pub fn sync_bounds_now_on_main_thread() {
    HOST.with(|h| {
        if let Ok(mut host) = h.try_borrow_mut() {
            if let Some(main_hwnd) = host.main_hwnd {
                host.scale_factor = crate::window_chrome::hwnd_scale_factor(main_hwnd);
            }
            apply_bounds_to_active(&host);
        }
    });
}

pub fn notify_window_moved(app: &AppHandle) {
    let _ = app.run_on_main_thread(move || {
        HOST.with(|h| {
            let host = h.borrow();
            for id_opt in [&host.active_tab_id, &host.secondary_tab_id] {
                if let Some(id) = id_opt {
                    if let Some(tc) = host.tabs.get(id) {
                        unsafe {
                            let _ = tc.controller.NotifyParentWindowPositionChanged();
                        }
                    }
                }
            }
        });
    });
}

pub fn update_layout(app: &AppHandle, insets: Option<LayoutInsets>) {
    let app_clone = app.clone();
    let _ = app.run_on_main_thread(move || {
        HOST.with(|h| {
            let mut host = h.borrow_mut();
            let scale = host
                .main_hwnd
                .map(crate::window_chrome::hwnd_scale_factor)
                .unwrap_or_else(|| {
                    app_clone
                        .get_webview_window("main")
                        .and_then(|w| w.scale_factor().ok())
                        .unwrap_or(1.0)
                });
            host.scale_factor = scale;
            if let Some(ins) = insets {
                host.insets = ins;
            }
            apply_bounds_to_active(&host);
        });
    });
}

pub fn set_split_tab(app: &AppHandle, state: Arc<SharedState>, secondary_id: Option<String>) {
    let app_clone = app.clone();
    let _ = app.run_on_main_thread(move || {
        let mut need_create: Option<(String, String, bool)> = None;
        if let Some(ref sid) = secondary_id {
            let tab_info = {
                let mut tabs = state.tabs.lock().unwrap();
                let now = unix_now();
                tabs.iter_mut().find(|t| t.id == *sid).map(|t| {
                    t.sleeping = false;
                    t.last_active_ts = now;
                    (t.url.clone(), t.incognito)
                })
            };
            if let Some((url, incog)) = tab_info {
                if !crate::state::is_internal_page(&url) {
                    let exists = HOST.with(|h| {
                        let host = h.borrow();
                        host.tabs.contains_key(sid) || host.pending_create.contains_key(sid)
                    });
                    if !exists {
                        need_create = Some((sid.clone(), url, incog));
                    }
                }
            }
        }

        HOST.with(|h| {
            let mut host = h.borrow_mut();
            host.secondary_tab_id = secondary_id;
            apply_bounds_to_active(&host);
        });

        if let Some((sid, url, incog)) = need_create {
            create_tab_controller(app_clone, state, sid, url, incog);
        }
    });
}

fn compute_rect(host: &WebViewHost) -> RECT {
    let Some(main_hwnd) = host.main_hwnd else {
        return RECT::default();
    };
    let mut rc = RECT::default();
    unsafe {
        let _ = GetClientRect(main_hwnd, &mut rc);
    }
    if host.is_fullscreen() {
        return RECT {
            left: 0,
            top: 0,
            right: rc.right.max(0),
            bottom: rc.bottom.max(0),
        };
    }
    let effective_top = if host.insets.top >= 36.0 {
        host.insets.top
    } else {
        75.0
    };
    let left_px = (host.insets.left * host.scale_factor).round() as i32;
    let top_px = (effective_top * host.scale_factor).round() as i32;
    let devtools_right = if host.devtools.open {
        host.devtools.width_px as f64
    } else {
        0.0
    };
    let right_px = ((host.insets.right + devtools_right) * host.scale_factor).round() as i32;
    RECT {
        left: left_px.min(rc.right),
        top: top_px.min(rc.bottom),
        right: (rc.right - right_px).max(left_px),
        bottom: rc.bottom,
    }
}

/// Apply or revert true Win32 borderless fullscreen on the window's current monitor (`rcMonitor`,
/// covering the Windows taskbar and supporting multi-monitor setups). Must be called on the main
/// thread WITHOUT holding a `HOST` `RefCell` borrow (because `SetWindowPos` triggers `WM_SIZE`).
fn sync_fullscreen_window_on_main_thread(app: &AppHandle) {
    enum Action {
        None,
        Enter(HWND),
        Exit(HWND, SavedWindowState),
    }

    let (action, is_fs) = HOST.with(|h| {
        let mut host = h.borrow_mut();
        let fs = host.is_fullscreen();
        let Some(hwnd) = host.main_hwnd else {
            return (Action::None, fs);
        };
        if fs && host.saved_window_state.is_none() {
            let mut rect = RECT::default();
            let mut placement = WINDOWPLACEMENT {
                length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            };
            let (style, ex_style, was_maximized) = unsafe {
                let _ = GetWindowRect(hwnd, &mut rect);
                let _ = GetWindowPlacement(hwnd, &mut placement);
                (
                    GetWindowLongPtrW(hwnd, GWL_STYLE),
                    GetWindowLongPtrW(hwnd, GWL_EXSTYLE),
                    IsZoomed(hwnd).as_bool(),
                )
            };
            host.saved_window_state = Some(SavedWindowState {
                style,
                ex_style,
                was_maximized,
                rect,
                placement,
            });
            (Action::Enter(hwnd), true)
        } else if !fs {
            if let Some(saved) = host.saved_window_state.take() {
                (Action::Exit(hwnd, saved), false)
            } else {
                (Action::None, false)
            }
        } else {
            (Action::None, fs)
        }
    });

    match action {
        Action::Enter(hwnd) => {
            crate::window_chrome::set_fullscreen_mode(true);
            unsafe {
                let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                let mut mi = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                    let m = mi.rcMonitor;
                    let cur_style = GetWindowLongPtrW(hwnd, GWL_STYLE);
                    let cur_ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                    if IsZoomed(hwnd).as_bool() {
                        let _ = ShowWindow(hwnd, SW_RESTORE);
                    }
                    let strip_style = (WS_CAPTION.0
                        | WS_THICKFRAME.0
                        | WS_MINIMIZEBOX.0
                        | WS_MAXIMIZEBOX.0
                        | WS_SYSMENU.0
                        | WS_MAXIMIZE.0) as isize;
                    let strip_ex = (WS_EX_DLGMODALFRAME.0
                        | WS_EX_WINDOWEDGE.0
                        | WS_EX_CLIENTEDGE.0
                        | WS_EX_STATICEDGE.0) as isize;
                    SetWindowLongPtrW(hwnd, GWL_STYLE, cur_style & !strip_style);
                    SetWindowLongPtrW(hwnd, GWL_EXSTYLE, cur_ex & !strip_ex);
                    let _ = SetWindowPos(
                        hwnd,
                        Some(HWND_TOP),
                        m.left,
                        m.top,
                        m.right - m.left,
                        m.bottom - m.top,
                        SWP_NOOWNERZORDER | SWP_FRAMECHANGED | SWP_SHOWWINDOW,
                    );
                }
            }
            let _ = app.emit("fullscreen-changed", true);
        }
        Action::Exit(hwnd, saved) => {
            crate::window_chrome::set_fullscreen_mode(false);
            unsafe {
                let clean_style = saved.style & !(WS_MAXIMIZE.0 as isize);
                SetWindowLongPtrW(hwnd, GWL_STYLE, clean_style);
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, saved.ex_style);
                let _ = SetWindowPlacement(hwnd, &saved.placement);
                if saved.was_maximized {
                    let _ = ShowWindow(hwnd, SW_MAXIMIZE);
                    let _ = SetWindowPos(
                        hwnd,
                        None,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_FRAMECHANGED,
                    );
                } else {
                    let _ = SetWindowPos(
                        hwnd,
                        None,
                        saved.rect.left,
                        saved.rect.top,
                        saved.rect.right - saved.rect.left,
                        saved.rect.bottom - saved.rect.top,
                        SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_FRAMECHANGED | SWP_SHOWWINDOW,
                    );
                }
            }
            let _ = app.emit("fullscreen-changed", false);
        }
        Action::None => {
            let _ = app.emit("fullscreen-changed", is_fs);
        }
    }

    HOST.with(|h| {
        apply_bounds_to_active(&h.borrow());
    });
}

fn exit_html_fullscreen_js_in_tab(tab_id: &str) {
    let wv_opt = HOST.with(|h| h.borrow().tabs.get(tab_id).map(|tc| tc.webview.clone()));
    if let Some(wv) = wv_opt {
        let hjs = HSTRING::from("try{if(document.fullscreenElement)document.exitFullscreen();}catch(_){}");
        unsafe {
            let _ = wv.ExecuteScript(&hjs, None);
        }
    }
}

fn set_html_fullscreen_on_main_thread(app: &AppHandle, tab_id: &str, entering: bool) {
    HOST.with(|h| {
        let mut host = h.borrow_mut();
        if entering {
            // Only honor HTML fullscreen from the currently active tab
            if host.active_tab_id.as_deref() == Some(tab_id) {
                host.html_fullscreen_tab_id = Some(tab_id.to_string());
            }
        } else if host.html_fullscreen_tab_id.as_deref() == Some(tab_id) {
            host.html_fullscreen_tab_id = None;
        }
    });
    sync_fullscreen_window_on_main_thread(app);
}

pub fn toggle_fullscreen(app: &AppHandle) {
    let app_cb = app.clone();
    let _ = app.run_on_main_thread(move || {
        let exit_tab = HOST.with(|h| {
            let mut host = h.borrow_mut();
            if host.is_fullscreen() {
                host.browser_fullscreen = false;
                host.html_fullscreen_tab_id.take()
            } else {
                host.browser_fullscreen = true;
                None
            }
        });
        if let Some(tid) = exit_tab {
            exit_html_fullscreen_js_in_tab(&tid);
        }
        sync_fullscreen_window_on_main_thread(&app_cb);
    });
}

pub fn exit_fullscreen(app: &AppHandle) {
    let app_cb = app.clone();
    let _ = app.run_on_main_thread(move || {
        let (was_fs, exit_tab) = HOST.with(|h| {
            let mut host = h.borrow_mut();
            let was = host.is_fullscreen();
            host.browser_fullscreen = false;
            (was, host.html_fullscreen_tab_id.take())
        });
        if let Some(tid) = exit_tab {
            exit_html_fullscreen_js_in_tab(&tid);
        }
        if was_fs {
            sync_fullscreen_window_on_main_thread(&app_cb);
        }
    });
}

/// Pause or resume drawing of the visible page(s) when the window becomes fully covered.
/// `still_valid` runs on the UI thread, where focus changes are handled too, so a late pause can
/// never hide the page of a window the user has just come back to.
pub fn set_window_covered(app: &AppHandle, covered: bool, still_valid: impl FnOnce() -> bool + Send + 'static) {
    let _ = app.run_on_main_thread(move || {
        if !still_valid() {
            return;
        }
        HOST.with(|h| {
            let mut host = h.borrow_mut();
            if host.covered != covered {
                host.covered = covered;
                apply_bounds_to_active(&host);
            }
        });
    });
}

pub fn main_window_covered(app: &AppHandle) -> bool {
    app.get_webview_window("main")
        .and_then(|w| w.hwnd().ok())
        .map(|h| crate::occlusion::is_window_covered(HWND(h.0)))
        .unwrap_or(false)
}

fn apply_bounds_to_active(host: &WebViewHost) {
    let rect = compute_rect(host);
    let width = (rect.right - rect.left).max(0);
    let height = (rect.bottom - rect.top).max(0);
    let is_fs = host.is_fullscreen();

    let has_split = !is_fs
        && host.secondary_tab_id.is_some()
        && host.secondary_tab_id != host.active_tab_id
        && host
            .secondary_tab_id
            .as_ref()
            .map(|id| host.tabs.contains_key(id))
            .unwrap_or(false);

    // Hide native WebView host when overlay is open (unless fullscreen) OR when active tab is NTP (unless split)
    let show_host = (is_fs || !host.insets.overlay_open)
        && width > 0
        && height > 0
        && (!host.active_is_ntp || has_split);

    if let Some(tab_host) = host.tab_host_hwnd {
        unsafe {
            if show_host {
                let _ = SetWindowPos(
                    tab_host,
                    Some(HWND_TOP),
                    rect.left,
                    rect.top,
                    width,
                    height,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            } else {
                let _ = ShowWindow(tab_host, SW_HIDE);
            }
        }
    }

    let (primary_rect, secondary_rect) = if has_split {
        let half = (width / 2).max(1);
        let gap = (3.0 * host.scale_factor).round() as i32;
        (
            RECT {
                left: 0,
                top: 0,
                right: (half - gap / 2).max(1),
                bottom: height,
            },
            RECT {
                left: (half + gap / 2).min(width),
                top: 0,
                right: width,
                bottom: height,
            },
        )
    } else {
        let full = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        (full, full)
    };

    // Trim the UI chrome WebView2 heap when side panels, overlays, and NTP are closed
    if let Some(ref cw) = host.chrome_webview {
        unsafe {
            if let Ok(cw19) = cw.cast::<ICoreWebView2_19>() {
                // Minimized (zero-size client area) also counts as idle: nothing is painted.
                let minimized = width == 0 || height == 0;
                let chrome_idle = minimized
                    || (host.insets.right <= 0.0 && !host.devtools.open && !host.insets.overlay_open && !host.active_is_ntp);
                let level = if chrome_idle {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
                } else {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
                };
                let _ = cw19.SetMemoryUsageTargetLevel(level);
            }
        }
    }

    for (id, tc) in &host.tabs {
        let is_primary = host.active_tab_id.as_deref() == Some(id.as_str()) && !host.active_is_ntp;
        let is_secondary = has_split && host.secondary_tab_id.as_deref() == Some(id.as_str());
        let visible = show_host && !host.covered && (is_primary || is_secondary);
        unsafe {
            if visible {
                let target_rect = if is_secondary {
                    secondary_rect
                } else {
                    primary_rect
                };
                if let Ok(wv3) = tc.webview.cast::<ICoreWebView2_3>() {
                    let _ = wv3.Resume();
                }
                let _ = tc.controller.SetBounds(target_rect);
                let _ = tc.controller.SetIsVisible(true);
                let _ = tc.controller.NotifyParentWindowPositionChanged();
            } else {
                let _ = tc.controller.SetIsVisible(false);
            }
            if let Ok(wv19) = tc.webview.cast::<ICoreWebView2_19>() {
                let level = if is_primary || is_secondary {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
                } else {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
                };
                let _ = wv19.SetMemoryUsageTargetLevel(level);
            }
        }
    }
}

/// Flush queued Ghost Window navigations once Tor reaches 100% bootstrap.
pub fn flush_pending_ghost_navs(app: &AppHandle, state: Arc<SharedState>) {
    let app_clone = app.clone();
    let _ = app.run_on_main_thread(move || {
        if !state.is_tor_ready() {
            return;
        }
        let queued: Vec<(String, String)> = HOST.with(|h| {
            h.borrow_mut().pending_ghost_navs.drain().collect()
        });
        for (tid, url) in queued {
            navigate_tab(&app_clone, state.clone(), tid, url);
        }
    });
}

pub fn activate_tab(app: &AppHandle, state: Arc<SharedState>, tab_id: String) {
    let app_clone = app.clone();
    let _ = app.run_on_main_thread(move || {
        let mut woke_up = false;
        let tab_info = {
            let mut tabs = state.tabs.lock().unwrap();
            let now = unix_now();
            tabs.iter_mut().find(|t| t.id == tab_id).map(|t| {
                t.last_active_ts = now;
                if t.sleeping {
                    t.sleeping = false;
                    woke_up = true;
                }
                (t.url.clone(), t.incognito)
            })
        };
        let Some((url, incognito)) = tab_info else {
            return;
        };

        let is_ntp = crate::state::is_internal_page(&url);
        if state.is_ghost_window && !is_ntp && !state.is_tor_ready() {
            HOST.with(|h| {
                let mut host = h.borrow_mut();
                host.active_tab_id = Some(tab_id.clone());
                host.active_is_ntp = false;
                host.pending_ghost_navs.insert(tab_id.clone(), url);
                apply_bounds_to_active(&host);
            });
            let _ = app_clone.emit("tabs-changed", ());
            return;
        }

        let (needs_create, exit_fs_tab) = HOST.with(|h| {
            let mut host = h.borrow_mut();
            let prev_fs_tab = if host.html_fullscreen_tab_id.as_deref() != Some(tab_id.as_str()) {
                host.html_fullscreen_tab_id.take()
            } else {
                None
            };
            host.active_tab_id = Some(tab_id.clone());
            host.active_is_ntp = is_ntp;
            apply_bounds_to_active(&host);
            (
                !is_ntp && !host.tabs.contains_key(&tab_id) && !host.pending_create.contains_key(&tab_id),
                prev_fs_tab,
            )
        });
        if let Some(prev_tid) = exit_fs_tab {
            exit_html_fullscreen_js_in_tab(&prev_tid);
            sync_fullscreen_window_on_main_thread(&app_clone);
        }

        HOST.with(|h| {
            let mut host = h.borrow_mut();
            if host.devtools.open {
                sync_devtools_attachment_on_main_thread(&app_clone, &mut host);
            }
        });

        if woke_up {
            let _ = app_clone.emit("tabs-changed", ());
        }

        if needs_create {
            let eff_incog = state.is_ghost_window || incognito;
            create_tab_controller(app_clone, state, tab_id, url, eff_incog);
        }
    });
}

pub fn navigate_tab(app: &AppHandle, state: Arc<SharedState>, tab_id: String, raw_url: String) {
    let app_clone = app.clone();
    let (strip_on, amp_on) = {
        let s = state.settings.lock().unwrap();
        (s.strip_tracking_params, s.redirect_amp)
    };
    let (url, _) = if raw_url.starts_with("http://") || raw_url.starts_with("https://") {
        state.ensure_filters_hydrated(app);
        sanitize_navigation_url(&raw_url, strip_on, amp_on)
    } else {
        (raw_url, false)
    };

    let _ = app.run_on_main_thread(move || {
        let is_ntp = crate::state::is_internal_page(&url);
        let incognito = {
            let mut tabs = state.tabs.lock().unwrap();
            if let Some(t) = tabs.iter_mut().find(|t| t.id == tab_id) {
                t.url = url.clone();
                t.sleeping = false;
                t.last_active_ts = unix_now();
                if is_ntp {
                    t.title = {
                        let it = crate::state::internal_page_title(&url).unwrap_or("New Tab");
                        if t.incognito && it == "New Tab" { "Private Tab".to_string() } else { it.to_string() }
                    };
                    t.loading = false;
                    t.reset_shield_counts();
                }
                t.incognito
            } else {
                false
            }
        };

        if is_ntp {
            HOST.with(|h| {
                let mut host = h.borrow_mut();
                host.pending_create.remove(&tab_id);
                host.pending_ghost_navs.remove(&tab_id);
                // Destroy any previous hidden WebView2 when returning to zero-RAM New Tab Page
                if let Some(tc) = host.tabs.remove(&tab_id) {
                    unsafe {
                        let _ = tc.controller.SetIsVisible(false);
                        let _ = tc.controller.Close();
                    }
                }
                if host.active_tab_id.as_deref() == Some(tab_id.as_str()) {
                    host.active_is_ntp = true;
                }
                apply_bounds_to_active(&host);
            });
            let _ = app_clone.emit("tabs-changed", ());
            return;
        }

        // Fail-closed in Ghost Window: NEVER load any web URL until Tor is 100% bootstrapped!
        if state.is_ghost_window && !state.is_tor_ready() {
            HOST.with(|h| {
                let mut host = h.borrow_mut();
                if host.active_tab_id.as_deref() == Some(tab_id.as_str()) {
                    host.active_is_ntp = false;
                }
                host.pending_ghost_navs.insert(tab_id.clone(), url.clone());
                apply_bounds_to_active(&host);
            });
            let _ = app_clone.emit("tabs-changed", ());
            return;
        }

        let existing = HOST.with(|h| {
            let mut host = h.borrow_mut();
            if host.active_tab_id.as_deref() == Some(tab_id.as_str()) {
                host.active_is_ntp = false;
            }
            if let Some(tc) = host.tabs.get(&tab_id) {
                apply_bounds_to_active(&host);
                Some(tc.webview.clone())
            } else {
                if host.pending_create.contains_key(&tab_id) {
                    host.pending_create.insert(tab_id.clone(), url.clone());
                }
                None
            }
        });

        if let Some(wv) = existing {
            let hurl = HSTRING::from(url.as_str());
            unsafe {
                let _ = wv.Navigate(&hurl);
            }
        } else {
            let already_pending = HOST.with(|h| h.borrow().pending_create.contains_key(&tab_id));
            if !already_pending {
                create_tab_controller(app_clone, state, tab_id, url, incognito);
            }
        }
    });
}

pub fn go_back(app: &AppHandle, tab_id: String) {
    let _ = app.run_on_main_thread(move || {
        HOST.with(|h| {
            if let Some(tc) = h.borrow().tabs.get(&tab_id) {
                unsafe {
                    let _ = tc.webview.GoBack();
                }
            }
        });
    });
}

pub fn go_forward(app: &AppHandle, tab_id: String) {
    let _ = app.run_on_main_thread(move || {
        HOST.with(|h| {
            if let Some(tc) = h.borrow().tabs.get(&tab_id) {
                unsafe {
                    let _ = tc.webview.GoForward();
                }
            }
        });
    });
}

pub fn reload_tab(app: &AppHandle, tab_id: String) {
    let _ = app.run_on_main_thread(move || {
        HOST.with(|h| {
            if let Some(tc) = h.borrow().tabs.get(&tab_id) {
                unsafe {
                    let _ = tc.webview.Reload();
                }
            }
        });
    });
}

pub fn stop_tab(app: &AppHandle, tab_id: String) {
    let _ = app.run_on_main_thread(move || {
        HOST.with(|h| {
            if let Some(tc) = h.borrow().tabs.get(&tab_id) {
                unsafe {
                    let _ = tc.webview.Stop();
                }
            }
        });
    });
}

pub fn set_tab_muted(app: &AppHandle, tab_id: String, muted: bool) {
    let _ = app.run_on_main_thread(move || {
        HOST.with(|h| {
            if let Some(tc) = h.borrow().tabs.get(&tab_id) {
                unsafe {
                    if let Ok(wv8) = tc.webview.cast::<ICoreWebView2_8>() {
                        let _ = wv8.SetIsMuted(muted);
                    }
                }
            }
        });
    });
}

pub fn set_tab_zoom(app: &AppHandle, tab_id: String, zoom: f64) {
    let clamped = zoom.clamp(0.5, 3.0);
    let _ = app.run_on_main_thread(move || {
        HOST.with(|h| {
            if let Some(tc) = h.borrow().tabs.get(&tab_id) {
                unsafe {
                    let _ = tc.controller.SetZoomFactor(clamped);
                }
            }
        });
    });
}

pub fn print_active_tab(app: &AppHandle) {
    let _ = app.run_on_main_thread(move || {
        HOST.with(|h| {
            let host = h.borrow();
            if let Some(active_id) = &host.active_tab_id {
                if let Some(tc) = host.tabs.get(active_id) {
                    unsafe {
                        if let Ok(wv16) = tc.webview.cast::<ICoreWebView2_16>() {
                            let _ = wv16.ShowPrintUI(COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER);
                        } else {
                            let _ = tc.webview.ExecuteScript(w!("window.print();"), None);
                        }
                    }
                }
            }
        });
    });
}

pub async fn save_active_tab_pdf(app: AppHandle, path: String) -> Result<(), String> {
    let (tx, rx) = tokio::sync::oneshot::channel::<Result<(), String>>();
    let scheduled = app.run_on_main_thread(move || {
        HOST.with(|h| {
            let host = h.borrow();
            let Some(active_id) = &host.active_tab_id else {
                let _ = tx.send(Err("No active tab".to_string()));
                return;
            };
            let Some(tc) = host.tabs.get(active_id) else {
                let _ = tx.send(Err("Tab has no live web page".to_string()));
                return;
            };
            let Ok(wv7) = tc.webview.cast::<ICoreWebView2_7>() else {
                let _ = tx.send(Err("PrintToPdf not supported by WebView2 runtime".to_string()));
                return;
            };
            let tx_cell = std::rc::Rc::new(RefCell::new(Some(tx)));
            let tx_cb = tx_cell.clone();
            let handler = PrintToPdfCompletedHandler::create(Box::new(move |err, ok| {
                if let Some(tx) = tx_cb.borrow_mut().take() {
                    if err.is_ok() && ok {
                        let _ = tx.send(Ok(()));
                    } else {
                        let _ = tx.send(Err("Failed to save PDF".to_string()));
                    }
                }
                Ok(())
            }));
            let hpath = HSTRING::from(path.as_str());
            unsafe {
                if let Err(e) = wv7.PrintToPdf(&hpath, None, &handler) {
                    if let Some(tx) = tx_cell.borrow_mut().take() {
                        let _ = tx.send(Err(format!("PrintToPdf error: {}", e)));
                    }
                }
            }
        });
    });
    if scheduled.is_err() {
        return Err("Failed to schedule PDF export".to_string());
    }
    rx.await.map_err(|_| "PDF export cancelled".to_string())?
}

/// Capture visible area or full page screenshot as PNG via WebView2 DevTools Protocol
/// (`Page.captureScreenshot`), zero extra dependencies and zero idle overhead!
pub async fn capture_active_tab_screenshot(
    app: AppHandle,
    path: String,
    full_page: bool,
) -> Result<String, String> {
    let (tx, rx) = tokio::sync::oneshot::channel::<Result<String, String>>();
    let path_cb = path.clone();
    let scheduled = app.run_on_main_thread(move || {
        HOST.with(|h| {
            let host = h.borrow();
            let Some(active_id) = &host.active_tab_id else {
                let _ = tx.send(Err("No active tab".to_string()));
                return;
            };
            let Some(tc) = host.tabs.get(active_id) else {
                let _ = tx.send(Err("Open a webpage first to take a screenshot".to_string()));
                return;
            };
            let params = if full_page {
                r#"{"format":"png","captureBeyondViewport":true}"#
            } else {
                r#"{"format":"png","captureBeyondViewport":false}"#
            };
            let tx_cell = std::rc::Rc::new(RefCell::new(Some(tx)));
            let tx_cb = tx_cell.clone();
            let handler =
                CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |err, json| {
                    if let Some(tx) = tx_cb.borrow_mut().take() {
                        if err.is_err() {
                            let _ = tx.send(Err("Screenshot capture failed".to_string()));
                            return Ok(());
                        }
                        let parsed = serde_json::from_str::<serde_json::Value>(&json).ok();
                        let b64 = parsed
                            .as_ref()
                            .and_then(|v| v.get("data"))
                            .and_then(|v| v.as_str());
                        match b64 {
                            Some(data) => {
                                match base64::engine::general_purpose::STANDARD.decode(data) {
                                    Ok(bytes) => match std::fs::write(&path_cb, bytes) {
                                        Ok(_) => {
                                            let _ = tx.send(Ok(path_cb.clone()));
                                        }
                                        Err(e) => {
                                            let _ = tx.send(Err(format!("Write error: {}", e)));
                                        }
                                    },
                                    Err(_) => {
                                        let _ = tx.send(Err("Invalid PNG payload".to_string()));
                                    }
                                }
                            }
                            None => {
                                let _ = tx.send(Err("Empty screenshot data".to_string()));
                            }
                        }
                    }
                    Ok(())
                }));
            let hmethod = HSTRING::from("Page.captureScreenshot");
            let hparams = HSTRING::from(params);
            unsafe {
                if let Err(e) = tc
                    .webview
                    .CallDevToolsProtocolMethod(&hmethod, &hparams, &handler)
                {
                    if let Some(tx) = tx_cell.borrow_mut().take() {
                        let _ = tx.send(Err(format!("CDP error: {}", e)));
                    }
                }
            }
        });
    });
    if scheduled.is_err() {
        return Err("Failed to schedule screenshot".to_string());
    }
    rx.await.map_err(|_| "Screenshot cancelled".to_string())?
}

pub fn pause_download(app: &AppHandle, state: Arc<SharedState>, dl_id: String) {
    let app_cb = app.clone();
    let _ = app.run_on_main_thread(move || {
        let mut ok = false;
        HOST.with(|h| {
            if let Some(op) = h.borrow().downloads.get(&dl_id) {
                unsafe {
                    if op.Pause().is_ok() {
                        ok = true;
                    }
                }
            }
        });
        if ok {
            let mut dls = state.downloads.lock().unwrap();
            if let Some(d) = dls.iter_mut().find(|d| d.id == dl_id) {
                d.paused = true;
                d.state = "paused".to_string();
                d.can_resume = true;
            }
            drop(dls);
            let _ = app_cb.emit("downloads-changed", ());
        }
    });
}

pub fn resume_download(app: &AppHandle, state: Arc<SharedState>, dl_id: String) {
    let app_cb = app.clone();
    let _ = app.run_on_main_thread(move || {
        let mut ok = false;
        HOST.with(|h| {
            if let Some(op) = h.borrow().downloads.get(&dl_id) {
                unsafe {
                    if op.Resume().is_ok() {
                        ok = true;
                    }
                }
            }
        });
        if ok {
            let mut dls = state.downloads.lock().unwrap();
            if let Some(d) = dls.iter_mut().find(|d| d.id == dl_id) {
                d.paused = false;
                d.state = "in_progress".to_string();
            }
            drop(dls);
            let _ = app_cb.emit("downloads-changed", ());
        }
    });
}

pub fn cancel_download(app: &AppHandle, state: Arc<SharedState>, dl_id: String) {
    let app_cb = app.clone();
    let _ = app.run_on_main_thread(move || {
        HOST.with(|h| {
            if let Some(op) = h.borrow_mut().downloads.remove(&dl_id) {
                unsafe {
                    let _ = op.Cancel();
                }
            }
        });
        let mut dls = state.downloads.lock().unwrap();
        if let Some(d) = dls.iter_mut().find(|d| d.id == dl_id) {
            d.paused = false;
            d.can_resume = false;
            d.state = "cancelled".to_string();
        }
        drop(dls);
        state.save_downloads();
        let _ = app_cb.emit("downloads-changed", ());
    });
}

pub fn close_tab_controller(app: &AppHandle, tab_id: String) {
    let app_cb = app.clone();
    let _ = app.run_on_main_thread(move || {
        let exited_html_fs = HOST.with(|h| {
            let mut host = h.borrow_mut();
            host.pending_create.remove(&tab_id);
            TAB_FRAMES.with(|f| f.borrow_mut().remove(&tab_id));
            if let Some(tc) = host.tabs.remove(&tab_id) {
                let closed_ok = unsafe {
                    let _ = tc.controller.SetIsVisible(false);
                    tc.controller.Close().is_ok()
                };
                if closed_ok {
                    schedule_trim_after_close();
                }
            }
            if host.devtools.attached_tab_id.as_deref() == Some(tab_id.as_str()) {
                detach_devtools_on_main_thread(&mut host, false);
            }
            if host.active_tab_id.as_deref() == Some(tab_id.as_str()) {
                host.active_tab_id = None;
            }
            if host.secondary_tab_id.as_deref() == Some(tab_id.as_str()) {
                host.secondary_tab_id = None;
            }
            let was_fs_tab = host.html_fullscreen_tab_id.as_deref() == Some(tab_id.as_str());
            if was_fs_tab {
                host.html_fullscreen_tab_id = None;
            }
            apply_bounds_to_active(&host);
            was_fs_tab
        });
        if exited_html_fs {
            sync_fullscreen_window_on_main_thread(&app_cb);
        }
    });
}

/// Destroy a hung or crashed tab's WebView2 controller cleanly and recreate it fresh at its URL.
pub fn recreate_tab_controller(app: &AppHandle, state: Arc<SharedState>, tab_id: String) {
    let app_clone = app.clone();
    let _ = app.run_on_main_thread(move || {
        let info = {
            let tabs = state.tabs.lock().unwrap();
            tabs.iter()
                .find(|t| t.id == tab_id)
                .map(|t| (t.url.clone(), t.incognito))
        };
        let Some((url, incognito)) = info else {
            return;
        };
        HOST.with(|h| {
            let mut host = h.borrow_mut();
            host.pending_create.remove(&tab_id);
            if let Some(tc) = host.tabs.remove(&tab_id) {
                unsafe {
                    let _ = tc.controller.SetIsVisible(false);
                    let _ = tc.controller.Close();
                }
            }
        });
        if !crate::state::is_internal_page(&url) && !url.is_empty() {
            let eff_incog = state.is_ghost_window || incognito;
            create_tab_controller(app_clone, state, tab_id, url, eff_incog);
        }
    });
}

/// Suspend hidden background tabs (not active, not split-screen, not playing audio) via
/// WebView2 `ICoreWebView2_3::TrySuspend` so 10+ open tabs consume ~0% idle CPU while keeping
/// instant resume with scroll position intact!
pub fn suspend_background_tabs(app: &AppHandle, state: Arc<SharedState>) {
    let now = unix_now();
    let eligible: Vec<String> = {
        let active_id = state.active_tab_id.lock().unwrap().clone();
        let sec_id = state.secondary_tab_id.lock().unwrap().clone();
        state
            .tabs
            .lock()
            .unwrap()
            .iter()
            .filter(|t| {
                !t.sleeping
                    && !t.playing_audio
                    && !t.pinned
                    && active_id.as_deref() != Some(t.id.as_str())
                    && sec_id.as_deref() != Some(t.id.as_str())
                    && !crate::state::is_internal_page(&t.url)
                    && !state.is_tab_transfer_active(&t.id)
                    && (now - t.last_active_ts) >= 15
            })
            .map(|t| t.id.clone())
            .collect()
    };
    if eligible.is_empty() {
        return;
    }
    let _ = app.run_on_main_thread(move || {
        let mut suspended_any = false;
        HOST.with(|h| {
            let host = h.borrow();
            for tid in eligible {
                if host.active_tab_id.as_deref() == Some(tid.as_str())
                    || host.secondary_tab_id.as_deref() == Some(tid.as_str())
                {
                    continue;
                }
                if let Some(tc) = host.tabs.get(&tid) {
                    unsafe {
                        if let Ok(wv8) = tc.webview.cast::<ICoreWebView2_8>() {
                            let mut playing = BOOL::default();
                            if wv8.IsDocumentPlayingAudio(&mut playing).is_ok()
                                && playing.as_bool()
                            {
                                continue;
                            }
                        }
                        if let Ok(wv3) = tc.webview.cast::<ICoreWebView2_3>() {
                            let mut is_susp = BOOL::default();
                            if wv3.IsSuspended(&mut is_susp).is_ok() && is_susp.as_bool() {
                                continue;
                            }
                            let _ = tc.controller.SetIsVisible(false);
                            let handler = TrySuspendCompletedHandler::create(Box::new(
                                |_err, is_successful| {
                                    if is_successful {
                                        schedule_trim(150, 5);
                                    }
                                    Ok(())
                                },
                            ));
                            if wv3.TrySuspend(&handler).is_ok() {
                                suspended_any = true;
                            }
                        }
                    }
                }
            }
        });
        if suspended_any {
            schedule_trim(600, 5);
        }
    });
}

/// Run a throttled working-set trim of this process tree after a short delay.
fn schedule_trim(delay_ms: u64, min_interval_secs: u64) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
        let _ = tauri::async_runtime::spawn_blocking(move || {
            let _ = crate::sys_monitor::trim_process_tree_working_set_throttled(min_interval_secs);
        })
        .await;
    });
}

/// Return freed renderer memory to the OS shortly after a tab controller was closed.
fn schedule_trim_after_close() {
    schedule_trim(300, 5);
}

/// Window minimized: drop the UI shell and every tab to the lowest memory target and
/// suspend all tabs that are not playing audio.
pub fn suspend_tabs_on_minimize(app: &AppHandle, state: Arc<SharedState>) {
    let _ = app.run_on_main_thread(move || {
        HOST.with(|h| {
            let host = h.borrow();
            unsafe {
                if let Some(ref cw) = host.chrome_webview {
                    if let Ok(cw19) = cw.cast::<ICoreWebView2_19>() {
                        let _ = cw19.SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW);
                    }
                }
                for (tid, tc) in &host.tabs {
                    if state.is_tab_transfer_active(tid) {
                        continue;
                    }
                    if let Ok(wv19) = tc.webview.cast::<ICoreWebView2_19>() {
                        let _ = wv19.SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW);
                    }
                    if let Ok(wv8) = tc.webview.cast::<ICoreWebView2_8>() {
                        let mut playing = BOOL::default();
                        if wv8.IsDocumentPlayingAudio(&mut playing).is_ok() && playing.as_bool() {
                            continue;
                        }
                    }
                    if let Ok(wv3) = tc.webview.cast::<ICoreWebView2_3>() {
                        let mut is_susp = BOOL::default();
                        if wv3.IsSuspended(&mut is_susp).is_ok() && is_susp.as_bool() {
                            continue;
                        }
                        let _ = tc.controller.SetIsVisible(false);
                        let handler = TrySuspendCompletedHandler::create(Box::new(|_err, _ok| Ok(())));
                        let _ = wv3.TrySuspend(&handler);
                    }
                }
            }
        });
    });
}

/// Destroy inactive tab WebViews to reclaim ~100% of renderer RAM while preserving tab metadata.
/// Never sleeps active tab, split-screen partner tab, or tabs playing audio!
pub fn sleep_tab_controller(app: &AppHandle, state: Arc<SharedState>, tab_id: String) {
    let app_clone = app.clone();
    let _ = app.run_on_main_thread(move || {
        let is_pinned = state.tabs.lock().unwrap().iter().any(|t| t.id == tab_id && t.pinned);
        if is_pinned || state.is_tab_transfer_active(&tab_id) {
            return;
        }
        let should_sleep = HOST.with(|h| {
            let host = h.borrow();
            if host.active_tab_id.as_deref() == Some(tab_id.as_str())
                || host.secondary_tab_id.as_deref() == Some(tab_id.as_str())
            {
                return false;
            }
            if let Some(tc) = host.tabs.get(&tab_id) {
                unsafe {
                    if let Ok(wv8) = tc.webview.cast::<ICoreWebView2_8>() {
                        let mut playing = BOOL::default();
                        if wv8.IsDocumentPlayingAudio(&mut playing).is_ok() && playing.as_bool() {
                            return false;
                        }
                    }
                }
                return true;
            }
            false
        });

        if should_sleep {
            // Never throw away something the user typed: a tab with edited form fields stays
            // awake (it is only frozen). Anything else is put to sleep and reloads on return.
            let wv = HOST.with(|h| h.borrow().tabs.get(&tab_id).map(|tc| tc.webview.clone()));
            let Some(wv) = wv else { return };
            let finish = move |dirty: bool| {
                if dirty {
                    return;
                }
                let closed = HOST.with(|h| {
                    let mut host = h.borrow_mut();
                    if host.active_tab_id.as_deref() == Some(tab_id.as_str())
                        || host.secondary_tab_id.as_deref() == Some(tab_id.as_str())
                    {
                        return false;
                    }
                    if let Some(tc) = host.tabs.remove(&tab_id) {
                        let closed_ok = unsafe {
                            let _ = tc.controller.SetIsVisible(false);
                            tc.controller.Close().is_ok()
                        };
                        if closed_ok {
                            schedule_trim_after_close();
                        }
                        return true;
                    }
                    false
                });
                if !closed {
                    return;
                }
                {
                    let mut tabs = state.tabs.lock().unwrap();
                    if let Some(t) = tabs.iter_mut().find(|t| t.id == tab_id) {
                        t.sleeping = true;
                        t.loading = false;
                    }
                }
                let _ = app_clone.emit("tabs-changed", ());
            };
            let handler = ExecuteScriptCompletedHandler::create(Box::new(move |err, result| {
                // A suspended or broken page cannot answer; it holds nothing typed we can see.
                let dirty = err.is_ok() && result.trim() == "true";
                finish(dirty);
                Ok(())
            }));
            unsafe {
                if let Ok(wv3) = wv.cast::<ICoreWebView2_3>() {
                    let _ = wv3.Resume();
                }
                // Set by the page script only on real keystrokes; script-filled fields don't count.
                const DIRTY_JS: &str = "window.__moonTyped === true";
                // If the script cannot even start, the handler never runs and the tab stays awake.
                let _ = wv.ExecuteScript(&HSTRING::from(DIRTY_JS), &handler);
            }
        }
    });
}

pub fn eval_in_tab(app: &AppHandle, tab_id: String, script: String) {
    let _ = app.run_on_main_thread(move || {
        HOST.with(|h| {
            if let Some(tc) = h.borrow().tabs.get(&tab_id) {
                let hjs = HSTRING::from(script.as_str());
                unsafe {
                    let _ = tc.webview.ExecuteScript(&hjs, None);
                }
            }
        });
    });
}

pub fn eval_in_active_tab(app: &AppHandle, script: String) {
    let _ = app.run_on_main_thread(move || {
        HOST.with(|h| {
            let host = h.borrow();
            if let Some(active_id) = &host.active_tab_id {
                if let Some(tc) = host.tabs.get(active_id) {
                    let hjs = HSTRING::from(script.as_str());
                    unsafe {
                        let _ = tc.webview.ExecuteScript(&hjs, None);
                    }
                }
            }
        });
    });
}

pub fn toggle_reader_mode(app: &AppHandle, accent: &str, font_size: u32, width: &str, font: &str, theme: &str, spacing: &str) {
    eval_in_active_tab(app, build_reader_mode_js(accent, font_size, width, font, theme, spacing));
}

pub fn trigger_pip_active_tab(app: &AppHandle) {
    eval_in_active_tab(app, TRIGGER_PIP_JS.to_string());
}

pub fn start_element_picker(app: &AppHandle, accent: &str) {
    eval_in_active_tab(app, build_element_picker_js(accent));
}

pub fn apply_force_dark_active(app: &AppHandle, enable: bool) {
    eval_in_active_tab(app, build_force_dark_js(enable));
}

pub fn find_in_active_tab(app: &AppHandle, query: String, forward: bool) {
    eval_in_active_tab(app, build_find_in_page_js(&query, forward));
}

pub fn autofill_active_tab(app: &AppHandle, username: String, password: String) {
    eval_in_active_tab(app, build_autofill_js(&username, &password));
}

/// Snapshot cookies from the current browsing profile so a detached window can keep the
/// same signed-in session after it starts in its own engine folder.
pub async fn dump_session_cookies(app: AppHandle) -> Vec<crate::importer::ImportedCookie> {
    let (tx, rx) = tokio::sync::oneshot::channel::<Vec<crate::importer::ImportedCookie>>();
    let scheduled = app.clone().run_on_main_thread(move || {
        let blocked = app.try_state::<Arc<SharedState>>().map(|st| {
            if st.is_ghost_window {
                return true;
            }
            let active = st.active_tab_id.lock().unwrap().clone();
            st.tabs.lock().unwrap().iter().any(|t| {
                active.as_deref() == Some(t.id.as_str()) && (t.incognito || t.container_id.is_some())
            })
        }).unwrap_or(true);
        if blocked {
            let _ = tx.send(Vec::new());
            return;
        }
        HOST.with(|h| {
            let host = h.borrow();
            // Only the ordinary browsing profile may be handed to a normal satellite.
            let target_wv = host.active_tab_id.as_ref().and_then(|id| {
                host.tabs.get(id).and_then(|t| {
                    if t.incognito {
                        None
                    } else {
                        Some(t.webview.clone())
                    }
                })
            });
            let Some(wv) = target_wv else {
                let _ = tx.send(Vec::new());
                return;
            };
            let tx_cell = std::rc::Rc::new(RefCell::new(Some(tx)));
            let tx_cb = tx_cell.clone();
            let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |err, json| {
                if let Some(tx) = tx_cb.borrow_mut().take() {
                    if err.is_ok() {
                        let _ = tx.send(crate::importer::parse_cdp_cookies(&json));
                    } else {
                        let _ = tx.send(Vec::new());
                    }
                }
                Ok(())
            }));
            let hmethod = HSTRING::from("Network.getAllCookies");
            let hparams = HSTRING::from("{}");
            unsafe {
                if wv.CallDevToolsProtocolMethod(&hmethod, &hparams, &handler).is_err() {
                    if let Some(tx) = tx_cell.borrow_mut().take() {
                        let _ = tx.send(Vec::new());
                    }
                }
            }
        });
    });
    if scheduled.is_err() {
        return Vec::new();
    }
    rx.await.unwrap_or_default()
}

static PENDING_HANDOFF_COOKIES: std::sync::Mutex<Vec<crate::importer::ImportedCookie>> =
    std::sync::Mutex::new(Vec::new());

fn apply_cookies_to_webview(wv: &ICoreWebView2, cookies: &[crate::importer::ImportedCookie]) {
    for c in cookies {
        let mut obj = serde_json::json!({
            "name": c.name,
            "value": c.value,
            "domain": c.host,
            "path": if c.path.is_empty() { "/" } else { c.path.as_str() },
            "secure": c.is_secure,
            "httpOnly": c.is_http_only,
        });
        if c.expires_utc > 0 {
            obj["expires"] = serde_json::json!(c.expires_utc as f64);
        }
        if let Ok(params) = serde_json::to_string(&obj) {
            let hparams = HSTRING::from(params.as_str());
            let noop = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
            unsafe {
                let _ = wv.CallDevToolsProtocolMethod(w!("Network.setCookie"), &hparams, &noop);
            }
        }
    }
}

/// Hold satellite handoff cookies until a normal browsing-profile tab WebView exists.
pub fn queue_session_cookies(cookies: Vec<crate::importer::ImportedCookie>) {
    if cookies.is_empty() {
        return;
    }
    // Applied later, when the first ordinary browsing-profile tab WebView is created.
    *PENDING_HANDOFF_COOKIES.lock().unwrap_or_else(|e| e.into_inner()) = cookies;
}

fn apply_pending_handoff_cookies(webview: &ICoreWebView2, incognito: bool) {
    if incognito {
        return;
    }
    let mut pending = PENDING_HANDOFF_COOKIES.lock().unwrap_or_else(|e| e.into_inner());
    if pending.is_empty() {
        return;
    }
    apply_cookies_to_webview(webview, &pending);
    pending.clear();
}

/// Apply opted-in imported cookies into WebView2's cookie jar via CDP `Network.setCookie`
/// (only called when the user explicitly opts into Cookies on the Import screen).
pub fn import_cookies_cdp(app: &AppHandle, cookies: Vec<crate::importer::ImportedCookie>) {
    if cookies.is_empty() {
        return;
    }
    let _ = app.run_on_main_thread(move || {
        HOST.with(|h| {
            let host = h.borrow();
            let target_wv = host
                .active_tab_id
                .as_ref()
                .and_then(|id| host.tabs.get(id))
                .map(|t| t.webview.clone())
                .or_else(|| host.chrome_webview.clone());
            let Some(wv) = target_wv else {
                return;
            };
            apply_cookies_to_webview(&wv, &cookies);
        });
    });
}

fn create_tab_controller(
    app: AppHandle,
    state: Arc<SharedState>,
    tab_id: String,
    initial_url: String,
    incognito: bool,
) {
    if !crate::state::is_internal_page(&initial_url) {
        state.ensure_filters_hydrated(&app);
    }
    let (parent_hwnd, env) = HOST.with(|h| {
        let mut host = h.borrow_mut();
        host.pending_create
            .insert(tab_id.clone(), initial_url.clone());
        let parent = host.tab_host_hwnd.or(host.main_hwnd);
        (parent, host.env.clone())
    });

    let (Some(parent_hwnd), Some(env)) = (parent_hwnd, env) else {
        HOST.with(|h| {
            let mut host = h.borrow_mut();
            host.pending_create.remove(&tab_id);
            host.deferred_creates
                .push((app, state, tab_id, initial_url, incognito));
        });
        return;
    };

    let container_id = if state.is_ghost_window || incognito {
        None
    } else {
        state
            .tabs
            .lock()
            .unwrap()
            .iter()
            .find(|t| t.id == tab_id)
            .and_then(|t| t.container_id.clone())
    };

    // Containers whose own engine cannot start run in the main one, in a separate profile.
    let container_id =
        container_id.filter(|c| !HOST.with(|h| h.borrow().container_fallbacks.contains(c)));
    if let Some(cid) = container_id {
        let cached = HOST.with(|h| h.borrow().container_envs.get(&cid).cloned());
        if let Some(cenv) = cached {
            create_tab_controller_inner(app, state, tab_id, incognito, parent_hwnd, cenv, true);
            return;
        }
        let is_first = HOST.with(|h| {
            let mut host = h.borrow_mut();
            let entry = host.pending_container_envs.entry(cid.clone()).or_default();
            let first = entry.is_empty();
            entry.push((app.clone(), state.clone(), tab_id.clone(), initial_url.clone(), incognito));
            first
        });
        if is_first {
            if let Some(cdir) = crate::state::container_data_dir(&cid) {
                let _ = std::fs::create_dir_all(&cdir);
                crate::audio_output::allow_device_choice(&cdir);
                let cdir_h = HSTRING::from(cdir.to_string_lossy().as_ref());
                let cid_cb = cid.clone();
                let fallback_env = env.clone();
                let parent_raw = parent_hwnd.0 as isize;
                let env_handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
                    move |err, created_env| {
                        let chosen = if err.is_ok() {
                            if let Some(ce) = created_env {
                                HOST.with(|h| {
                                    h.borrow_mut().container_envs.insert(cid_cb.clone(), ce.clone());
                                });
                                ce
                            } else {
                                mark_container_fallback(&cid_cb);
                                fallback_env.clone()
                            }
                        } else {
                            mark_container_fallback(&cid_cb);
                            fallback_env.clone()
                        };
                        let queued = HOST.with(|h| {
                            h.borrow_mut()
                                .pending_container_envs
                                .remove(&cid_cb)
                                .unwrap_or_default()
                        });
                        let ph = HWND(parent_raw as *mut core::ffi::c_void);
                        for (q_app, q_state, q_tid, _q_url, q_incog) in queued {
                            create_tab_controller_inner(
                                q_app,
                                q_state,
                                q_tid,
                                q_incog,
                                ph,
                                chosen.clone(),
                                true,
                            );
                        }
                        Ok(())
                    },
                ));
                unsafe {
                    let options = container_environment_options();
                    if CreateCoreWebView2EnvironmentWithOptions(
                        windows::core::PCWSTR::null(),
                        windows::core::PCWSTR(cdir_h.as_ptr()),
                        &options,
                        &env_handler,
                    )
                    .is_err()
                    {
                        mark_container_fallback(&cid);
                        let queued = HOST.with(|h| {
                            h.borrow_mut()
                                .pending_container_envs
                                .remove(&cid)
                                .unwrap_or_default()
                        });
                        for (q_app, q_state, q_tid, _q_url, q_incog) in queued {
                            create_tab_controller_inner(
                                q_app,
                                q_state,
                                q_tid,
                                q_incog,
                                parent_hwnd,
                                env.clone(),
                                true,
                            );
                        }
                    }
                }
                return;
            }
        } else {
            return;
        }
    }

    create_tab_controller_inner(app, state, tab_id, incognito, parent_hwnd, env, true);
}

/// Complete a deferred window.open(): attach `webview` as the new window (keeps opener) or
/// cancel the request when no WebView could be created. Returns true if the popup was attached
/// (the engine then loads its page); on false the caller must navigate the tab itself.
/// A popup always inherits its opener's profile: Ghost/private openers can only spawn
/// Ghost/private popups, and an empty URI (window.open() + document.write) is still managed.
pub(crate) fn popup_tab_profile(uri: &str, is_ghost_window: bool, opener_private: bool) -> (String, bool) {
    let url = if uri.is_empty() { "about:blank".to_string() } else { uri.to_string() };
    (url, is_ghost_window || opener_private)
}

fn finish_pending_popup(tab_id: &str, webview: Option<&ICoreWebView2>) -> bool {
    let pending = HOST.with(|h| h.borrow_mut().pending_popups.remove(tab_id));
    let Some((args, deferral)) = pending else {
        return false;
    };
    unsafe {
        let attached = webview.map(|wv| args.SetNewWindow(wv).is_ok()).unwrap_or(false);
        if !attached {
            let _ = args.SetHandled(true);
        }
        let _ = deferral.Complete();
        // Not attached: the caller loads the address itself instead of leaving a blank tab.
        attached
    }
}

static BROWSER_ARGS: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Remember the engine arguments the main browser was started with, for container tabs.
pub fn set_browser_args(args: &str) {
    let _ = BROWSER_ARGS.set(args.to_string());
}

/// Containers run in their own engine instance, which inherits nothing from the main one. Give it
/// exactly the same arguments, or container tabs would skip the proxy/VPN, custom DNS, WebRTC
/// leak protection and third-party cookie blocking.
fn container_environment_options() -> ICoreWebView2EnvironmentOptions {
    let options = CoreWebView2EnvironmentOptions::default();
    if let Some(args) = BROWSER_ARGS.get() {
        unsafe { options.set_additional_browser_arguments(args.clone()) };
    }
    options.into()
}

/// This container's own engine could not start (for example its folder is in use by an instance
/// with other settings), so its tabs run in the main engine this session.
fn mark_container_fallback(container_id: &str) {
    HOST.with(|h| {
        h.borrow_mut().container_fallbacks.insert(container_id.to_string());
    });
}

/// A container folder still held by an engine with other settings (typically one that is closing
/// after a VPN or DNS change) only fails here, when its first tab is created. Try once more after
/// a moment, then use the fallback profile. Returns false when the tab is not in a container of
/// its own, so the normal error handling applies.
fn retry_container_tab(app: &AppHandle, state: &Arc<SharedState>, tab_id: &str, incognito: bool) -> bool {
    let cid = {
        let tabs = state.tabs.lock().unwrap();
        tabs.iter().find(|t| t.id == tab_id && !t.incognito).and_then(|t| t.container_id.clone())
    };
    let Some(cid) = cid.filter(|_| !incognito && !state.is_ghost_window) else {
        return false;
    };
    let retry = HOST.with(|h| {
        let mut host = h.borrow_mut();
        if host.container_fallbacks.contains(&cid) {
            return None;
        }
        host.container_envs.remove(&cid);
        let url = host.pending_create.get(tab_id).cloned().unwrap_or_default();
        let first = host.container_retries.insert(tab_id.to_string());
        if !first {
            host.container_fallbacks.insert(cid.clone());
        }
        Some((url, first))
    });
    let Some((url, first)) = retry else {
        return false;
    };
    let (app, state, tab_id) = (app.clone(), state.clone(), tab_id.to_string());
    tauri::async_runtime::spawn(async move {
        if first {
            tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
        }
        let app_main = app.clone();
        let _ = app.run_on_main_thread(move || {
            create_tab_controller(app_main, state, tab_id, url, incognito);
        });
    });
    true
}

/// Storage profile for a tab. A container that had to fall back to the main engine still gets a
/// profile of its own, so it never shares cookies or sign-ins with normal tabs.
fn profile_name_for(incognito: bool, fallback_container: Option<&str>) -> String {
    match (incognito, fallback_container) {
        (true, _) => "incognito".to_string(),
        (false, Some(id)) => format!("container-{id}"),
        (false, None) => "browsing".to_string(),
    }
}

fn create_tab_controller_inner(
    app: AppHandle,
    state: Arc<SharedState>,
    tab_id: String,
    incognito: bool,
    parent_hwnd: HWND,
    env: ICoreWebView2Environment,
    try_with_options: bool,
) {
    let fallback_container = {
        let cid = state
            .tabs
            .lock()
            .unwrap()
            .iter()
            .find(|t| t.id == tab_id)
            .and_then(|t| t.container_id.clone());
        cid.filter(|c| HOST.with(|h| h.borrow().container_fallbacks.contains(c)))
    };
    let profile_name = HSTRING::from(profile_name_for(incognito, fallback_container.as_deref()));
    let tab_id_cb = tab_id.clone();
    let app_cb = app.clone();
    let state_cb = state.clone();
    let env_cb = env.clone();
    let parent_raw = parent_hwnd.0 as isize;

    let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
        move |err, controller| {
            if err.is_err() || controller.is_none() {
                if retry_container_tab(&app_cb, &state_cb, &tab_id_cb, incognito) {
                    return Ok(());
                }
                if try_with_options {
                    let retry_parent = HWND(parent_raw as *mut core::ffi::c_void);
                    create_tab_controller_inner(
                        app_cb.clone(),
                        state_cb.clone(),
                        tab_id_cb.clone(),
                        incognito,
                        retry_parent,
                        env_cb.clone(),
                        false,
                    );
                    return Ok(());
                }
                HOST.with(|h| {
                    h.borrow_mut().pending_create.remove(&tab_id_cb);
                });
                finish_pending_popup(&tab_id_cb, None);
                return Ok(());
            }
            let controller = controller.unwrap();

            let still_exists = {
                let tabs = state_cb.tabs.lock().unwrap();
                tabs.iter().any(|t| t.id == tab_id_cb)
            };
            if !still_exists {
                HOST.with(|h| {
                    h.borrow_mut().pending_create.remove(&tab_id_cb);
                });
                finish_pending_popup(&tab_id_cb, None);
                unsafe {
                    let _ = controller.Close();
                }
                return Ok(());
            }

            let Ok(webview) = (unsafe { controller.CoreWebView2() }) else {
                HOST.with(|h| {
                    h.borrow_mut().pending_create.remove(&tab_id_cb);
                });
                finish_pending_popup(&tab_id_cb, None);
                return Ok(());
            };

            unsafe {
                if let Ok(c2) = controller.cast::<ICoreWebView2Controller2>() {
                    let _ = c2.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR {
                        A: 255,
                        R: 13,
                        G: 15,
                        B: 23,
                    });
                }
            }

            attach_accelerator_shortcuts(&controller, app_cb.clone());

            // One bridge token per WebView, shared by this tab's injected script and its handlers.
            let middle_token = new_middle_click_token();
            let audio_token = new_middle_click_token();
            configure_webview_security_and_handlers(
                &controller,
                &webview,
                &env_cb,
                app_cb.clone(),
                state_cb.clone(),
                tab_id_cb.clone(),
                incognito,
                middle_token.clone(),
            );

            HOST.with(|h| {
                let mut host = h.borrow_mut();
                host.tabs.insert(
                    tab_id_cb.clone(),
                    TabController {
                        controller,
                        webview: webview.clone(),
                        init_script_id: None,
                        audio_script_id: None,
                        incognito,
                        middle_token,
                        audio_token: audio_token.clone(),
                    },
                );
                if host.devtools.open && host.active_tab_id.as_deref() == Some(tab_id_cb.as_str()) {
                    sync_devtools_attachment_on_main_thread(&app_cb, &mut host);
                }
                apply_bounds_to_active(&host);
            });
            let tab_has_container = state_cb
                .tabs
                .lock()
                .unwrap()
                .iter()
                .any(|t| t.id == tab_id_cb && t.container_id.is_some());
            if !incognito && !tab_has_container {
                apply_pending_handoff_cookies(&webview, incognito);
            }
            if !incognito {
                ext_sync_once(&app_cb, &state_cb);
            }

            // True HTML5 Fullscreen (YouTube, video players, element.requestFullscreen)
            {
                let app_fs = app_cb.clone();
                let tid_fs = tab_id_cb.clone();
                let mut fs_token = 0i64;
                let fs_handler = ContainsFullScreenElementChangedEventHandler::create(Box::new(
                    move |wv_opt, _| {
                        if let Some(wv) = wv_opt {
                            let mut contains = BOOL(0);
                            if unsafe { wv.ContainsFullScreenElement(&mut contains) }.is_ok() {
                                set_html_fullscreen_on_main_thread(
                                    &app_fs,
                                    &tid_fs,
                                    contains.as_bool(),
                                );
                            }
                        }
                        Ok(())
                    },
                ));
                unsafe {
                    let _ = webview.add_ContainsFullScreenElementChanged(&fs_handler, &mut fs_token);
                }
            }

            // Ghost Window ONLY: set native Chromium/V8 timezone (America/New_York) & locale (en_US)
            // before document-start script registration and initial navigation.
            if state_cb.is_ghost_window {
                unsafe {
                    apply_ghost_cdp_tz_locale(&webview);
                }
            }

            // Register the consolidated document-start script, then the audio one, and ONLY navigate
            // inside the last completion callback so farbling + WebRTC + storage protections ALWAYS run before
            // the first byte of page JS in main frame AND every iframe!
            // Start recording native middle-button input before any page script can run.
            install_middle_mouse_hook();
            let middle_token = HOST.with(|h| {
                h.borrow()
                    .tabs
                    .get(&tab_id_cb)
                    .map(|tc| tc.middle_token.clone())
                    .unwrap_or_default()
            });
            let init_src = build_tab_init_script(&state_cb, &middle_token);
            let hinit = HSTRING::from(init_src.as_str());
            let tab_id_init = tab_id_cb.clone();
            let init_handler = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(
                Box::new(move |serr, script_id| {
                    if serr.is_ok() && !script_id.is_empty() {
                        HOST.with(|h| {
                            if let Some(tc) = h.borrow_mut().tabs.get_mut(&tab_id_init) {
                                tc.init_script_id = Some(script_id);
                            }
                        });
                    }
                    Ok(())
                }),
            );
            // Always present, also without a chosen device: it is what hides device names from sites.
            let haudio = HSTRING::from(route_script_for(&state_cb, &tab_id_cb, &audio_token));
            let tab_id_script = tab_id_cb.clone();
            let wv_script = webview.clone();
            let script_handler = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(
                Box::new(move |serr, script_id| {
                    if serr.is_ok() && !script_id.is_empty() {
                        keep_document_script(&tab_id_script, &wv_script, script_id, |tc| &mut tc.audio_script_id);
                    }
                    let target_url = HOST.with(|h| h.borrow_mut().pending_create.remove(&tab_id_script));
                    if finish_pending_popup(&tab_id_script, Some(&wv_script)) {
                        return Ok(());
                    }
                    if let Some(url) = target_url {
                        if !url.is_empty() && !crate::state::is_internal_page(&url) {
                            let hurl = HSTRING::from(url.as_str());
                            unsafe {
                                let _ = wv_script.Navigate(&hurl);
                            }
                        }
                    }
                    Ok(())
                }),
            );
            unsafe {
                let _ = webview.AddScriptToExecuteOnDocumentCreated(&hinit, &init_handler);
                if webview
                    .AddScriptToExecuteOnDocumentCreated(&haudio, &script_handler)
                    .is_err()
                {
                    let target_url = HOST.with(|h| h.borrow_mut().pending_create.remove(&tab_id_cb));
                    if finish_pending_popup(&tab_id_cb, Some(&webview)) {
                        return Ok(());
                    }
                    if let Some(url) = target_url {
                        if !url.is_empty() && !crate::state::is_internal_page(&url) {
                            let hurl = HSTRING::from(url.as_str());
                            let _ = webview.Navigate(&hurl);
                        }
                    }
                }
            }

            Ok(())
        },
    ));

    unsafe {
        if try_with_options {
            if let Ok(env10) = env.cast::<ICoreWebView2Environment10>() {
                if let Ok(opts) = env10.CreateCoreWebView2ControllerOptions() {
                    let _ = opts.SetProfileName(&profile_name);
                    let _ = opts.SetIsInPrivateModeEnabled(incognito);
                    if env10
                        .CreateCoreWebView2ControllerWithOptions(parent_hwnd, &opts, &handler)
                        .is_ok()
                    {
                        return;
                    }
                }
            }
        }
        let _ = env.CreateCoreWebView2Controller(parent_hwnd, &handler);
    }
}

/// Forward standard browser keyboard shortcuts from inside focused WebView2 tabs to MoonBrowser UI.
fn attach_accelerator_shortcuts(controller: &ICoreWebView2Controller, app: AppHandle) {
    let mut token = 0i64;
    let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_ctrl, args| {
        let Some(args) = args else { return Ok(()) };
        let mut kind = COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN;
        if unsafe { args.KeyEventKind(&mut kind) }.is_err() {
            return Ok(());
        }
        if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
            && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
        {
            return Ok(());
        }
        let mut vk = 0u32;
        if unsafe { args.VirtualKey(&mut vk) }.is_err() {
            return Ok(());
        }

        let ctrl = unsafe { (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0 };
        let shift = unsafe { (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0 };
        let alt = unsafe { (GetKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0 };

        let action: Option<&str> = match (ctrl, shift, alt, vk) {
            (true, false, false, 0x54) => Some("new_tab"),          // Ctrl+T
            (true, true, false, 0x54) => Some("reopen_closed"),     // Ctrl+Shift+T
            (true, true, false, 0x44) => Some("duplicate_tab"),     // Ctrl+Shift+D
            (true, true, false, 0x4E) => Some("new_incognito"),     // Ctrl+Shift+N
            (true, true, false, 0x47) => Some("new_ghost"),         // Ctrl+Shift+G
            (true, false, false, 0x57) => Some("close_tab"),        // Ctrl+W
            (true, false, false, 0x73) => Some("close_tab"),        // Ctrl+F4
            (true, false, false, 0x4B) => Some("cmd_palette"),      // Ctrl+K
            (true, true, false, 0x41) => Some("tab_search"),        // Ctrl+Shift+A
            (true, false, false, 0x4C) => Some("focus_omnibox"),    // Ctrl+L
            (false, false, true, 0x44) => Some("focus_omnibox"),    // Alt+D
            (true, false, false, 0x46) => Some("find_in_page"),     // Ctrl+F
            (true, false, false, 0x47) => Some("find_next"),        // Ctrl+G
            (false, false, false, 0x72) => Some("find_next"),       // F3
            (false, true, false, 0x72) => Some("find_prev"),        // Shift+F3
            (true, false, false, 0x48) => Some("panel_history"),    // Ctrl+H
            (true, false, false, 0x4A) => Some("panel_downloads"),  // Ctrl+J
            (true, false, false, 0x44) => Some("bookmark"),         // Ctrl+D
            (true, false, false, 0x50) => Some("print"),            // Ctrl+P
            (true, false, false, 0x4D) => Some("mute_tab"),         // Ctrl+M
            (false, false, false, 0x7B) => Some("devtools_toggle"),   // F12
            (true, true, false, 0x49) => Some("devtools_elements"),   // Ctrl+Shift+I
            (true, true, false, 0x4A) => Some("devtools_console"),    // Ctrl+Shift+J
            (true, true, false, 0x43) => Some("devtools_picker"),     // Ctrl+Shift+C
            (true, true, false, 0x52) => Some("reader_mode"),       // Ctrl+Shift+R
            (true, false, false, 0x52) => Some("reload"),           // Ctrl+R
            (false, false, false, 0x74) => Some("reload"),          // F5
            (false, false, false, 0x7A) => Some("toggle_fullscreen"), // F11
            (false, false, false, 0x1B) => {
                // Esc: let WebView2 handle HTML fullscreen exit natively; if only F11 browser
                // fullscreen is active, exit it cleanly.
                let only_browser_fs = HOST.with(|h| {
                    let host = h.borrow();
                    host.browser_fullscreen && host.html_fullscreen_tab_id.is_none()
                });
                if only_browser_fs {
                    Some("exit_fullscreen")
                } else {
                    None
                }
            }
            (true, false, false, 0xBB) => Some("zoom_in"),          // Ctrl+=
            (true, false, false, 0x6B) => Some("zoom_in"),          // Ctrl+Num+
            (true, false, false, 0xBD) => Some("zoom_out"),         // Ctrl+-
            (true, false, false, 0x6D) => Some("zoom_out"),         // Ctrl+Num-
            (true, false, false, 0x30) => Some("zoom_reset"),       // Ctrl+0
            (true, false, false, 0x09) => Some("next_tab"),         // Ctrl+Tab
            (true, true, false, 0x09) => Some("prev_tab"),          // Ctrl+Shift+Tab
            (false, false, true, 0x25) => Some("nav_back"),         // Alt+Left
            (false, false, true, 0x27) => Some("nav_forward"),      // Alt+Right
            (true, false, false, v) if (0x31..=0x39).contains(&v) => match v {
                0x31 => Some("tab_1"),
                0x32 => Some("tab_2"),
                0x33 => Some("tab_3"),
                0x34 => Some("tab_4"),
                0x35 => Some("tab_5"),
                0x36 => Some("tab_6"),
                0x37 => Some("tab_7"),
                0x38 => Some("tab_8"),
                _ => Some("tab_9"),
            },
            _ => None,
        };

        if let Some(act) = action {
            unsafe {
                let _ = args.SetHandled(true);
            }
            let _ = app.emit("shortcut", act);
        }
        Ok(())
    }));
    unsafe {
        let _ = controller.add_AcceleratorKeyPressed(&handler, &mut token);
    }
}

pub fn build_desktop_chrome_ua(default_ua: &str, browser_version: Option<&str>) -> String {
    let major = extract_chrome_major(default_ua)
        .or_else(|| browser_version.and_then(extract_leading_major))
        .unwrap_or_else(|| "134".to_string());
    format!(
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{}.0.0.0 Safari/537.36",
        major
    )
}

fn extract_chrome_major(ua: &str) -> Option<String> {
    let idx = ua.find("Chrome/")?;
    let rest = &ua[idx + "Chrome/".len()..];
    extract_leading_major(rest)
}

fn extract_leading_major(ver: &str) -> Option<String> {
    let digits: String = ver
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    if digits.len() >= 2 {
        Some(digits)
    } else {
        None
    }
}

/// Chromium's own GREASE brand for a major version, so the brand list looks like real Chrome.
fn chrome_grease_brand(major: u32) -> (String, &'static str) {
    const CHARS: [&str; 11] = [" ", "(", ":", "-", ".", "/", ")", ";", "=", "?", "_"];
    const VERSIONS: [&str; 3] = ["8", "99", "24"];
    let brand = format!(
        "Not{}A{}Brand",
        CHARS[(major as usize) % 11],
        CHARS[(major as usize + 1) % 11]
    );
    (brand, VERSIONS[(major as usize) % 3])
}

/// DevTools `Emulation.setUserAgentOverride` parameters: the desktop Chrome user agent plus
/// matching client-hint metadata (brands, full versions, platform), applied to every context.
pub fn chrome_ua_override_json(chrome_ua: &str, browser_ver: Option<&str>) -> String {
    let full = browser_ver
        .and_then(|v| v.split_whitespace().next())
        .filter(|v| v.chars().all(|c| c.is_ascii_digit() || c == '.') && v.contains('.'))
        .map(|v| v.to_string())
        .or_else(|| {
            chrome_ua
                .split("Chrome/")
                .nth(1)
                .and_then(|r| r.split_whitespace().next())
                .map(|v| v.to_string())
        })
        .unwrap_or_else(|| "120.0.0.0".to_string());
    let major: u32 = full.split('.').next().and_then(|m| m.parse().ok()).unwrap_or(120);
    let (grease, grease_ver) = chrome_grease_brand(major);
    let m = major.to_string();
    let mut brands = vec![
        (grease.clone(), grease_ver.to_string()),
        ("Chromium".to_string(), m.clone()),
        ("Google Chrome".to_string(), m.clone()),
    ];
    let mut full_list = vec![
        (grease, format!("{grease_ver}.0.0.0")),
        ("Chromium".to_string(), full.clone()),
        ("Google Chrome".to_string(), full.clone()),
    ];
    // Same brand order rule Chromium uses
    const ORDERS: [[usize; 3]; 6] = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]];
    let order = ORDERS[(major as usize) % 6];
    let arrange = |list: &mut Vec<(String, String)>| {
        let src = list.clone();
        for (i, item) in src.into_iter().enumerate() {
            list[order[i]] = item;
        }
    };
    arrange(&mut brands);
    arrange(&mut full_list);
    let to_json = |l: &Vec<(String, String)>| {
        l.iter()
            .map(|(b, v)| serde_json::json!({ "brand": b, "version": v }))
            .collect::<Vec<_>>()
    };
    serde_json::json!({
        "userAgent": chrome_ua,
        "userAgentMetadata": {
            "brands": to_json(&brands),
            "fullVersionList": to_json(&full_list),
            "fullVersion": full,
            "platform": "Windows",
            "platformVersion": "15.0.0",
            "architecture": "x86",
            "model": "",
            "mobile": false,
            "bitness": "64",
            "wow64": false
        }
    })
    .to_string()
}

pub fn sanitize_client_hints_brand(val: &str) -> Option<String> {
    if !val.contains("Edge") && !val.contains("WebView") {
        return None;
    }
    let mut parts: Vec<String> = Vec::new();
    let mut has_chrome = false;
    for raw_part in val.split(',') {
        let part = raw_part.trim();
        if part.is_empty() || part.contains("WebView") {
            continue;
        }
        if part.contains("Microsoft Edge") {
            if !has_chrome {
                parts.push(part.replace("Microsoft Edge", "Google Chrome"));
                has_chrome = true;
            }
        } else {
            if part.contains("Google Chrome") {
                has_chrome = true;
            }
            parts.push(part.to_string());
        }
    }
    let joined = parts.join(", ");
    if joined != val && !joined.is_empty() {
        Some(joined)
    } else {
        None
    }
}

fn configure_webview_security_and_handlers(
    controller: &ICoreWebView2Controller,
    webview: &ICoreWebView2,
    env: &ICoreWebView2Environment,
    app: AppHandle,
    state: Arc<SharedState>,
    tab_id: String,
    incognito: bool,
    middle_token: String,
) {
    unsafe {
        // Strict Tracking Prevention (blocks third-party tracking cookies & storage cleanly)
        if state.is_ghost_window || state.settings.lock().unwrap().block_third_party_cookies {
            if let Ok(wv13) = webview.cast::<ICoreWebView2_13>() {
                if let Ok(profile) = wv13.Profile() {
                    if let Ok(prof3) = profile.cast::<ICoreWebView2Profile3>() {
                        let _ = prof3.SetPreferredTrackingPreventionLevel(
                            COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT,
                        );
                    }
                }
            }
        }

        // Safe WebView2 defaults + Chrome desktop User-Agent
        if let Ok(settings) = webview.Settings() {
            let _ = settings.SetAreHostObjectsAllowed(false);
            let _ = settings.SetIsBuiltInErrorPageEnabled(true);
            let _ = settings.SetIsStatusBarEnabled(false);
            let _ = settings.SetIsScriptEnabled(true);
            let _ = settings.SetIsWebMessageEnabled(true);
            let _ = settings.SetAreDefaultContextMenusEnabled(true);
            if let Ok(s2) = settings.cast::<ICoreWebView2Settings2>() {
                let mut ua_ptr = PWSTR::null();
                let default_ua = if s2.UserAgent(&mut ua_ptr).is_ok() {
                    take_pwstr(ua_ptr)
                } else {
                    String::new()
                };
                let mut ver_ptr = PWSTR::null();
                let browser_ver = if env.BrowserVersionString(&mut ver_ptr).is_ok() {
                    Some(take_pwstr(ver_ptr))
                } else {
                    None
                };
                let chrome_ua = build_desktop_chrome_ua(&default_ua, browser_ver.as_deref());
                let hua = HSTRING::from(chrome_ua.as_str());
                let _ = s2.SetUserAgent(&hua);
                // Set the same identity at engine level so pages, iframes and workers all
                // report one consistent browser (a mismatch makes bot checks loop forever)
                let ua_params = chrome_ua_override_json(&chrome_ua, browser_ver.as_deref());
                let ua_cb = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
                let _ = webview.CallDevToolsProtocolMethod(
                    w!("Emulation.setUserAgentOverride"),
                    &HSTRING::from(ua_params.as_str()),
                    &ua_cb,
                );
            }
            if let Ok(s4) = settings.cast::<ICoreWebView2Settings4>() {
                let _ = s4.SetIsPasswordAutosaveEnabled(false);
                let _ = s4.SetIsGeneralAutofillEnabled(false);
            }
            // Privacy: Microsoft SmartScreen reputation checks send visited URLs to Microsoft.
            // MoonBrowser blocks phishing/malware locally instead (Moon SafeGuard: OpenPhish + URLhaus
            // lists), so SmartScreen is opt-in, OFF by default, and never on in Ghost Windows.
            if let Ok(s8) = settings.cast::<ICoreWebView2Settings8>() {
                let smartscreen_on =
                    state.settings.lock().unwrap().smartscreen_active(state.is_ghost_window);
                let _ = s8.SetIsReputationCheckingRequired(smartscreen_on);
            }
        }

        // 1. Network Ad/Tracker/Fingerprinter/Cookie-Banner Blocker (matched off UI thread via deferral!)
        //    + Sec-GPC (NO DNT) + Referrer Trim + Client Hints cleanup.
        //    In Normal windows we register "*" on every non-XHR/Fetch context plus targeted
        //    ad/tracker/telemetry XHR/Fetch filters. Avoiding a blanket wildcard on XHR/Fetch prevents
        //    WebView2 from serializing multi-megabyte upload bodies over COM/Mojo IPC on the UI thread,
        //    restoring full native upload throughput. Ghost windows keep ALL for Tor fail-closed.
        if state.is_ghost_window {
            let _ = webview.AddWebResourceRequestedFilter(w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL);
        } else {
            for ctx in [
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_TEXT_TRACK,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_EVENT_SOURCE,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MANIFEST,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SIGNED_EXCHANGE,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_CSP_VIOLATION_REPORT,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_OTHER,
            ] {
                let _ = webview.AddWebResourceRequestedFilter(w!("*"), ctx);
            }
            for pat in AD_TRACKER_XHR_FILTERS {
                let hpat = HSTRING::from(*pat);
                let _ = webview.AddWebResourceRequestedFilter(
                    &hpat,
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST,
                );
                let _ = webview.AddWebResourceRequestedFilter(
                    &hpat,
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH,
                );
            }
        }
        let state_wr = state.clone();
        let tab_wr = tab_id.clone();
        let app_wr = app.clone();
        let env_wr = env.clone();
        let mut token = 0i64;
        let wr_handler = WebResourceRequestedEventHandler::create(Box::new(move |wv, args| {
            let Some(args) = args else { return Ok(()) };
            // Ghost Window fail-closed: drop EVERY network request if Tor is not bootstrapped & alive
            if state_wr.is_ghost_window && !state_wr.is_tor_ready() {
                if let Ok(env2) = env_wr.cast::<ICoreWebView2Environment2>() {
                    if let Ok(resp) = env2.CreateWebResourceResponse(
                        None,
                        503,
                        w!("Tor Not Ready"),
                        w!("Content-Type: text/plain"),
                    ) {
                        let _ = args.SetResponse(&resp);
                    }
                }
                return Ok(());
            }
            let Ok(req) = args.Request() else {
                return Ok(());
            };
            let mut uri_ptr = PWSTR::null();
            if req.Uri(&mut uri_ptr).is_err() {
                return Ok(());
            }
            let req_url = take_pwstr(uri_ptr);

            // Zero-overhead fast-exit for inline data:/blob:/about: subresources (never blocked,
            // avoids COM Source()/Method()/Headers() round-trips on web apps and canvas benchmarks).
            if is_non_network_inline_scheme(&req_url) {
                return Ok(());
            }

            // Defense-in-depth: block all file:// subresource and document loads from web content,
            // allowing ONLY explicit OS-launched CLI file:// documents and their same-folder assets.
            if is_file_scheme(&req_url) {
                let src_for_file = wv
                    .as_ref()
                    .and_then(|w| {
                        let mut src_ptr = PWSTR::null();
                        if w.Source(&mut src_ptr).is_ok() {
                            Some(take_pwstr(src_ptr))
                        } else {
                            None
                        }
                    })
                    .unwrap_or_default();
                if !state_wr.is_allowed_cli_file_subresource(&req_url, &src_for_file) {
                    if let Ok(env2) = env_wr.cast::<ICoreWebView2Environment2>() {
                        if let Ok(resp) = env2.CreateWebResourceResponse(
                            None,
                            403,
                            w!("Forbidden"),
                            w!("Content-Type: text/plain"),
                        ) {
                            let _ = args.SetResponse(&resp);
                        }
                    }
                    return Ok(());
                }
            }

            let mut ctx = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL;
            let _ = args.ResourceContext(&mut ctx);

            let source_url = wv
                .and_then(|w| {
                    let mut src_ptr = PWSTR::null();
                    if w.Source(&mut src_ptr).is_ok() {
                        Some(take_pwstr(src_ptr))
                    } else {
                        None
                    }
                })
                .unwrap_or_default();

            let shields_active =
                state_wr.is_ghost_window || state_wr.adblock.is_active_for_url(&source_url);
            let mut is_iframe_doc = false;
            // Hyperlink auditing (<a ping>) has its own resource context
            let is_ping_audit = ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING;
            // Opening the headers of a request that carries a body (POST, PUT...) breaks that
            // request in WebView2: verification checks (Cloudflare and others) then loop forever.
            // Only GET/HEAD requests get header privacy tweaks; bodies are never touched.
            let mut method_ptr = PWSTR::null();
            let method = if req.Method(&mut method_ptr).is_ok() { take_pwstr(method_ptr) } else { String::new() };
            let headers_safe = method.is_empty()
                || method.eq_ignore_ascii_case("GET")
                || method.eq_ignore_ascii_case("HEAD");

            // A document request whose headers cannot be read (POST) is checked by the blocker
            // as an embedded frame: unknown never means "top-level page, skip blocking"
            if !headers_safe && ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT {
                is_iframe_doc = true;
            }
            if let Some(headers) = req.Headers().ok().filter(|_| headers_safe) {
                if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT {
                    let mut dest_ptr = PWSTR::null();
                    if headers.GetHeader(w!("Sec-Fetch-Dest"), &mut dest_ptr).is_ok() {
                        let dest = take_pwstr(dest_ptr);
                        if dest.eq_ignore_ascii_case("iframe") || dest.eq_ignore_ascii_case("frame")
                        {
                            is_iframe_doc = true;
                        }
                    }
                }

                // Clean Edge/WebView Client Hints brands
                for hdr in [w!("Sec-CH-UA"), w!("Sec-CH-UA-Full-Version-List")] {
                    let mut val_ptr = PWSTR::null();
                    if headers.GetHeader(hdr, &mut val_ptr).is_ok() {
                        let val = take_pwstr(val_ptr);
                        if let Some(clean) = sanitize_client_hints_brand(&val) {
                            let hclean = HSTRING::from(clean.as_str());
                            let _ = headers.SetHeader(hdr, &hclean);
                        }
                    }
                }

                // Send Global Privacy Control (Sec-GPC: 1) ONLY — omit DNT (reduces fingerprint bits)
                if state_wr.is_ghost_window {
                    let _ = headers.SetHeader(w!("Accept-Language"), w!("en-US,en;q=0.9"));
                }
                if shields_active {
                    let _ = headers.SetHeader(w!("Sec-GPC"), w!("1"));

                    let mut ref_ptr = PWSTR::null();
                    if headers.GetHeader(w!("Referer"), &mut ref_ptr).is_ok() {
                        let ref_val = take_pwstr(ref_ptr);
                        if let Some(trimmed) = trim_cross_origin_referer(&ref_val, &req_url) {
                            if trimmed.is_empty() {
                                let _ = headers.RemoveHeader(w!("Referer"));
                            } else {
                                let href = HSTRING::from(trimmed.as_str());
                                let _ = headers.SetHeader(w!("Referer"), &href);
                            }
                        }
                    }
                }
            }

            let res_type: &'static str = match ctx {
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => {
                    if is_iframe_doc {
                        "subdocument"
                    } else {
                        "document"
                    }
                }
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => "stylesheet",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => "image",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => "media",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => "font",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => "script",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST
                | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH => "xmlhttprequest",
                _ => "other",
            };

            let is_mixed_content = res_type != "document"
                && source_url.starts_with("https://")
                && req_url.starts_with("http://");

            // Fast O(1) immediate blocks (mixed content or hyperlink ping audit)
            if is_mixed_content || (is_ping_audit && shields_active) {
                if let Ok(env2) = env_wr.cast::<ICoreWebView2Environment2>() {
                    if let Ok(resp) = env2.CreateWebResourceResponse(
                        None,
                        204,
                        w!("No Content"),
                        w!("Content-Type: text/plain"),
                    ) {
                        let _ = args.SetResponse(&resp);
                    }
                }
                if is_ping_audit && shields_active {
                    let mut tabs = state_wr.tabs.lock().unwrap();
                    if let Some(t) = tabs.iter_mut().find(|t| t.id == tab_wr) {
                        t.blocked_count = t.blocked_count.saturating_add(1);
                        t.trackers_blocked = t.trackers_blocked.saturating_add(1);
                    }
                    drop(tabs);
                    let _ = app_wr.emit("tabs-changed", ());
                }
                return Ok(());
            }

            // Never block top-level document or non-HTTP(S) schemes; skip deferral when shields are off
            if !shields_active
                || res_type == "document"
                || (!req_url.starts_with("http://") && !req_url.starts_with("https://"))
            {
                return Ok(());
            }

            // O(1) fast-path for clean same-host first-party assets (eliminates deferral IPC overhead
            // on Speedometer / web apps while keeping 100% of third-party & suspicious first-party adblocking!)
            if let (Some(req_host), Some(src_host)) =
                (extract_host(&req_url), extract_host(&source_url))
            {
                if req_host == src_host
                    && !src_host.ends_with("youtube.com")
                    && !src_host.contains(".google.")
                    && !src_host.starts_with("google.")
                {
                    if !has_suspicious_first_party_token(&req_url) {
                        return Ok(());
                    }
                }
            }

            // Offload adblock/tracker/malware matching OFF the UI thread using WebView2 Deferral!
            if let Ok(deferral) = args.GetDeferral() {
                let def_id = HOST.with(|h| {
                    let mut host = h.borrow_mut();
                    host.next_deferral_id = host.next_deferral_id.wrapping_add(1);
                    let id = host.next_deferral_id;
                    host.pending_deferrals.insert(id, (args.clone(), deferral));
                    id
                });
                let state_bg = state_wr.clone();
                let app_bg = app_wr.clone();
                let tab_bg = tab_wr.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    let block_cat = state_bg
                        .adblock
                        .check_request(&req_url, &source_url, res_type);
                    let app_ui = app_bg.clone();
                    let _ = app_bg.run_on_main_thread(move || {
                        let entry = HOST.with(|h| {
                            let mut host = h.borrow_mut();
                            let pair = host.pending_deferrals.remove(&def_id);
                            let env_opt = host.env.clone();
                            (pair, env_opt)
                        });
                        if let (Some((ev_args, def)), env_opt) = entry {
                            if let Some(cat) = block_cat {
                                if let Some(env_ref) = env_opt {
                                    if let Ok(env2) = env_ref.cast::<ICoreWebView2Environment2>() {
                                        // Blocked requests must FAIL like a network error, as with a standard
                                        // ad blocker: an empty success lets ad scripts and anti-adblock checks
                                        // treat the ad as loaded. Pointing the request at 0.0.0.0 fails at once
                                        // inside the engine (nothing leaves the computer). Frames keep an empty
                                        // page so blocked ad slots never show an error page.
                                        let is_frame = res_type == "subdocument" || res_type == "document";
                                        let failed = !is_frame
                                            && ev_args
                                                .Request()
                                                .and_then(|r| r.SetUri(w!("https://0.0.0.0/")))
                                                .is_ok();
                                        if !failed {
                                            if let Ok(resp) = env2.CreateWebResourceResponse(
                                                None,
                                                204,
                                                w!("No Content"),
                                                w!("Content-Type: text/plain"),
                                            ) {
                                                let _ = ev_args.SetResponse(&resp);
                                            }
                                        }
                                    }
                                }
                                {
                                    let mut tabs = state_bg.tabs.lock().unwrap();
                                    if let Some(t) = tabs.iter_mut().find(|t| t.id == tab_bg) {
                                        t.blocked_count = t.blocked_count.saturating_add(1);
                                        match cat {
                                            BlockCategory::Ad => {
                                                t.ads_blocked = t.ads_blocked.saturating_add(1)
                                            }
                                            BlockCategory::Tracker | BlockCategory::Malware => {
                                                t.trackers_blocked =
                                                    t.trackers_blocked.saturating_add(1)
                                            }
                                            BlockCategory::Fingerprinter => {
                                                t.fingerprinters_blocked =
                                                    t.fingerprinters_blocked.saturating_add(1)
                                            }
                                            BlockCategory::CookieBanner => {
                                                t.cookie_banners_blocked =
                                                    t.cookie_banners_blocked.saturating_add(1)
                                            }
                                        }
                                    }
                                }
                                let _ = app_ui.emit("tabs-changed", ());
                            }
                            let _ = def.Complete();
                        }
                    });
                });
            }
            Ok(())
        }));
        let _ = webview.add_WebResourceRequested(&wr_handler, &mut token);

        // 2. NavigationStarting: block file://, strip tracking params / unwrap redirects / rewrite AMP, enforce HTTPS-only
        let state_ns = state.clone();
        let tab_ns = tab_id.clone();
        let app_ns = app.clone();
        let ns_handler = NavigationStartingEventHandler::create(Box::new(move |wv, args| {
            let Some(args) = args else { return Ok(()) };
            let mut uri_ptr = PWSTR::null();
            if args.Uri(&mut uri_ptr).is_err() {
                return Ok(());
            }
            let uri = take_pwstr(uri_ptr);

            if is_blocked_navigation_scheme(&uri) && !state_ns.is_allowed_cli_file_url(&uri) {
                let _ = args.SetCancel(true);
                return Ok(());
            }

            // Ghost Window fail-closed: cancel ANY navigation if Tor isn't ready & alive!
            if state_ns.is_ghost_window {
                if !state_ns.is_tor_ready() {
                    let _ = args.SetCancel(true);
                    return Ok(());
                }
                if let Some(ref wv_ref) = wv {
                    apply_ghost_cdp_tz_locale(wv_ref);
                }
            }

            // Redirect unwrap + AMP canonical rewrite + tracking param strip
            if uri.starts_with("http://") || uri.starts_with("https://") {
                let (strip_on, amp_on) = {
                    let s = state_ns.settings.lock().unwrap();
                    (s.strip_tracking_params, s.redirect_amp)
                };
                if state_ns.adblock.is_active_for_url(&uri) {
                    let (clean_uri, changed) = sanitize_navigation_url(&uri, strip_on, amp_on);
                    if changed && clean_uri != uri {
                        let _ = args.SetCancel(true);
                        if let Some(wv) = wv {
                            let hclean = HSTRING::from(clean_uri.as_str());
                            let _ = wv.Navigate(&hclean);
                        }
                        return Ok(());
                    }
                }
            }

            // Moon SafeGuard: 100% local phishing / malware / cached revoked-cert guard (0ms on clean pages)
            if uri.starts_with("http://") || uri.starts_with("https://") {
                let host = extract_host(&uri).unwrap_or_default();
                let sg_allowed = !host.is_empty()
                    && state_ns
                        .safeguard_allowed_hosts
                        .lock()
                        .unwrap()
                        .contains(&host);
                let safeguard_on = state_ns.settings.lock().unwrap().safeguard_enabled;
                if safeguard_on && !sg_allowed {
                    if let Some(hit) = state_ns.safeguard.check_navigation(&uri) {
                        let _ = args.SetCancel(true);
                        let ev = crate::safeguard::SafeGuardWarningEvent {
                            tab_id: tab_ns.clone(),
                            url: uri,
                            host,
                            kind: hit.kind.to_string(),
                            title: hit.title.to_string(),
                            detail: hit.detail,
                            code: hit.code.to_string(),
                        };
                        state_ns.last_safeguard_block.lock().unwrap().replace(ev.clone());
                        let _ = app_ns.emit("safeguard-warning", ev);
                        return Ok(());
                    }

                    // Async online OCSP/CRL revocation check (normal window + direct connection ONLY;
                    // NEVER called in Ghost Window or with custom proxy so zero traffic leaks!)
                    let direct_conn = !state_ns.is_ghost_window
                        && state_ns.settings.lock().unwrap().proxy_mode == "off";
                    if direct_conn && uri.starts_with("https://") {
                        if let Some((rev_host, rev_port, rev_key)) =
                            state_ns.safeguard.claim_revocation_check(&uri)
                        {
                            let st_rev = state_ns.clone();
                            let app_rev = app_ns.clone();
                            let tab_rev = tab_ns.clone();
                            let uri_rev = uri.clone();
                            tauri::async_runtime::spawn_blocking(move || {
                                let revoked = crate::safeguard::check_cert_revoked_winhttp(
                                    &rev_host, rev_port,
                                );
                                st_rev.safeguard.finish_revocation_check(&rev_key, revoked);
                                if revoked {
                                    let allowed_now = st_rev
                                        .safeguard_allowed_hosts
                                        .lock()
                                        .unwrap()
                                        .contains(&rev_host);
                                    if allowed_now {
                                        return;
                                    }
                                    let ev = crate::safeguard::SafeGuardWarningEvent {
                                        tab_id: tab_rev.clone(),
                                        url: uri_rev,
                                        host: rev_host.clone(),
                                        kind: "revoked_cert".to_string(),
                                        title: "Certificate Revoked (Unsafe Connection)"
                                            .to_string(),
                                        detail: format!(
                                            "The TLS certificate for {} has been revoked by its Certificate Authority (verified via live OCSP/CRL check).",
                                            rev_host
                                        ),
                                        code: "ERR_CERT_REVOKED".to_string(),
                                    };
                                    st_rev
                                        .last_safeguard_block
                                        .lock()
                                        .unwrap()
                                        .replace(ev.clone());
                                    let app_ui = app_rev.clone();
                                    let _ = app_rev.run_on_main_thread(move || {
                                        HOST.with(|h| {
                                            if let Some(tc) = h.borrow().tabs.get(&tab_rev) {
                                                let mut src_ptr = PWSTR::null();
                                                let cur = if tc.webview.Source(&mut src_ptr).is_ok()
                                                {
                                                    take_pwstr(src_ptr)
                                                } else {
                                                    String::new()
                                                };
                                                let cur_host = extract_host(&cur).unwrap_or_default();
                                                // A new tab still shows about:blank while its first
                                                // navigation is pending: stop that one too.
                                                if cur_host == rev_host || cur_host.is_empty() {
                                                    let _ = tc.webview.Stop();
                                                    let _ = tc.webview.Navigate(w!("about:blank"));
                                                }
                                            }
                                        });
                                        let _ = app_ui.emit("safeguard-warning", ev);
                                    });
                                }
                            });
                        }
                    }
                }
            }

            // HTTPS-only check
            if uri.starts_with("http://") {
                let https_only = state_ns.settings.lock().unwrap().https_only;
                if https_only {
                    let host = extract_host(&uri).unwrap_or_default();
                    let allowed = state_ns
                        .http_allowed_hosts
                        .lock()
                        .unwrap()
                        .contains(&host);
                    if !allowed {
                        let _ = args.SetCancel(true);
                        state_ns.last_https_warning.lock().unwrap().replace(uri.clone());
                        let _ = app_ns.emit(
                            "https-warning",
                            HttpsWarningEvent {
                                tab_id: tab_ns.clone(),
                                url: uri,
                                host,
                            },
                        );
                        return Ok(());
                    }
                }
            }

            {
                let mut tabs = state_ns.tabs.lock().unwrap();
                if let Some(t) = tabs.iter_mut().find(|t| t.id == tab_ns) {
                    t.loading = true;
                    t.sleeping = false;
                    t.reset_shield_counts();
                    t.url = uri;
                }
            }
            let _ = app_ns.emit("tabs-changed", ());
            Ok(())
        }));
        let _ = webview.add_NavigationStarting(&ns_handler, &mut token);

        // 2b. FrameNavigationStarting: block ad/tracker/promo iframes
        let state_fn = state.clone();
        let tab_fn = tab_id.clone();
        let app_fn = app.clone();
        let fn_handler = NavigationStartingEventHandler::create(Box::new(move |wv, args| {
            let Some(args) = args else { return Ok(()) };
            if state_fn.is_ghost_window && !state_fn.is_tor_ready() {
                let _ = args.SetCancel(true);
                return Ok(());
            }
            let mut uri_ptr = PWSTR::null();
            if args.Uri(&mut uri_ptr).is_err() {
                return Ok(());
            }
            let frame_uri = take_pwstr(uri_ptr);
            let source_url = wv
                .and_then(|w| {
                    let mut src_ptr = PWSTR::null();
                    if w.Source(&mut src_ptr).is_ok() {
                        Some(take_pwstr(src_ptr))
                    } else {
                        None
                    }
                })
                .unwrap_or_default();

            if let Some(cat) = state_fn
                .adblock
                .check_request(&frame_uri, &source_url, "subdocument")
            {
                let _ = args.SetCancel(true);
                let mut tabs = state_fn.tabs.lock().unwrap();
                if let Some(t) = tabs.iter_mut().find(|t| t.id == tab_fn) {
                    t.blocked_count = t.blocked_count.saturating_add(1);
                    match cat {
                        BlockCategory::Ad => t.ads_blocked = t.ads_blocked.saturating_add(1),
                        BlockCategory::Tracker | BlockCategory::Malware => {
                            t.trackers_blocked = t.trackers_blocked.saturating_add(1)
                        }
                        BlockCategory::Fingerprinter => {
                            t.fingerprinters_blocked = t.fingerprinters_blocked.saturating_add(1)
                        }
                        BlockCategory::CookieBanner => {
                            t.cookie_banners_blocked = t.cookie_banners_blocked.saturating_add(1)
                        }
                    }
                }
                drop(tabs);
                let _ = app_fn.emit("tabs-changed", ());
            }
            Ok(())
        }));
        let _ = webview.add_FrameNavigationStarting(&fn_handler, &mut token);

        // 3. NavigationCompleted: cosmetic CSS, per-site zoom, Force Dark, optional converter, history, autofill
        let state_nc = state.clone();
        let tab_nc = tab_id.clone();
        let app_nc = app.clone();
        let ctrl_nc = controller.clone();
        let nc_handler = NavigationCompletedEventHandler::create(Box::new(move |wv, args| {
            let Some(wv) = wv else { return Ok(()) };
            if let Some(ref nc_args) = args {
                let mut ok_b = BOOL::default();
                let _ = nc_args.IsSuccess(&mut ok_b);
                let mut err_status = webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_WEB_ERROR_STATUS(0);
                let _ = nc_args.WebErrorStatus(&mut err_status);
                state_nc.last_nav_status.lock().unwrap().replace((ok_b.as_bool(), err_status.0));
            }
            let mut src_ptr = PWSTR::null();
            let current_url = if wv.Source(&mut src_ptr).is_ok() {
                take_pwstr(src_ptr)
            } else {
                String::new()
            };
            let mut title_ptr = PWSTR::null();
            let current_title = if wv.DocumentTitle(&mut title_ptr).is_ok() {
                take_pwstr(title_ptr)
            } else {
                String::new()
            };
            let mut can_back_b = BOOL::default();
            let _ = wv.CanGoBack(&mut can_back_b);
            let can_back = can_back_b.as_bool();
            let mut can_fwd_b = BOOL::default();
            let _ = wv.CanGoForward(&mut can_fwd_b);
            let can_fwd = can_fwd_b.as_bool();

            {
                let mut tabs = state_nc.tabs.lock().unwrap();
                if let Some(t) = tabs.iter_mut().find(|t| t.id == tab_nc) {
                    t.loading = false;
                    t.sleeping = false;
                    if !current_url.is_empty() {
                        t.url = current_url.clone();
                    }
                    if !current_title.is_empty() {
                        t.title = current_title.clone();
                    }
                    t.can_go_back = can_back;
                    t.can_go_forward = can_fwd;
                }
            }

            if !incognito
                && !state_nc.is_ghost_window
                && (current_url.starts_with("http://") || current_url.starts_with("https://"))
            {
                state_nc.record_history(&current_title, &current_url);
            }

            if let Ok(log_path) = std::env::var("MOON_LINK_VERIFY_LOG") {
                if !log_path.trim().is_empty() {
                    let tabs_snap: Vec<serde_json::Value> = state_nc
                        .tabs
                        .lock()
                        .unwrap()
                        .iter()
                        .map(|t| {
                            serde_json::json!({
                                "id": t.id,
                                "url": t.url,
                                "title": t.title,
                                "loading": t.loading,
                            })
                        })
                        .collect();
                    let active_now = state_nc.active_tab_id.lock().unwrap().clone();
                    let line = serde_json::json!({
                        "pid": std::process::id(),
                        "tab_id": tab_nc,
                        "url": current_url,
                        "title": current_title,
                        "active_tab_id": active_now,
                        "tab_count": tabs_snap.len(),
                        "tabs": tabs_snap,
                    });
                    if let Ok(mut f) = std::fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(&log_path)
                    {
                        use std::io::Write as _;
                        let _ = writeln!(f, "{}", line);
                    }
                }
            }

            // Apply per-site zoom factor & Force Dark if configured
            if let Some(host) = extract_host(&current_url) {
                let zoom = state_nc
                    .site_zoom
                    .lock()
                    .unwrap()
                    .get(&host)
                    .copied()
                    .unwrap_or(1.0);
                let _ = ctrl_nc.SetZoomFactor(zoom);

                let force_dark = state_nc.force_dark_domains.lock().unwrap().contains(&host);
                if force_dark {
                    let fd_js = build_force_dark_js(true);
                    let hjs = HSTRING::from(fd_js.as_str());
                    let _ = wv.ExecuteScript(&hjs, None);
                }
            }

            // Inject cosmetic ad & cookie-banner hiding selectors
            let selectors = state_nc.adblock.cosmetic_selectors_for_url(&current_url);
            let cos_js = build_cosmetic_inject_js(&selectors);
            if !cos_js.is_empty() {
                let hjs = HSTRING::from(cos_js.as_str());
                let _ = wv.ExecuteScript(&hjs, None);
            }
            // Inject user's custom cosmetic rules ONLY when this host has saved rules
            if let Some(h_name) = extract_host(&current_url) {
                let custom_sels = state_nc
                    .custom_cosmetic_rules
                    .lock()
                    .unwrap()
                    .get(&h_name)
                    .cloned();
                if let Some(sels) = custom_sels {
                    let cjs = build_custom_cosmetic_inject_js(&sels);
                    if !cjs.is_empty() {
                        let hjs = HSTRING::from(cjs.as_str());
                        let _ = wv.ExecuteScript(&hjs, None);
                    }
                }
            }

            // Optional Currency / Unit Hover Converter (strictly OFF by default!)
            if state_nc.settings.lock().unwrap().hover_converter_enabled {
                let conv_js = HSTRING::from(HOVER_CONVERTER_SCRIPT);
                let _ = wv.ExecuteScript(&conv_js, None);
            }

            if !state_nc.is_ghost_window {
                // Lightweight Userscripts (.user.js): strictly skipped in Ghost Windows, zero overhead when none enabled
                if state_nc.userscripts.has_enabled_scripts() {
                    for us_js in state_nc.userscripts.scripts_for_url(
                        &current_url,
                        &["document-start", "document-end", "document-idle"],
                    ) {
                        let hjs = HSTRING::from(us_js.as_str());
                        let _ = wv.ExecuteScript(&hjs, None);
                    }
                }

                let pwd_js = HSTRING::from(PASSWORD_MANAGER_SCRIPT);
                let _ = wv.ExecuteScript(&pwd_js, None);

                if let Ok(u) = url::Url::parse(&current_url) {
                    let origin = u.origin().ascii_serialization();
                    let matches = state_nc.vault.lock().unwrap().find_for_origin(&origin);
                    if let Some(first) = matches.first() {
                        let fill_js = build_autofill_js(&first.username, &first.password);
                        let hjs = HSTRING::from(fill_js.as_str());
                        let _ = wv.ExecuteScript(&hjs, None);
                    }
                }
            }

            let _ = app_nc.emit("tabs-changed", ());
            Ok(())
        }));
        let _ = webview.add_NavigationCompleted(&nc_handler, &mut token);

        // 4. SourceChanged
        let state_sc = state.clone();
        let tab_sc = tab_id.clone();
        let app_sc = app.clone();
        let sc_handler = SourceChangedEventHandler::create(Box::new(move |wv, _args| {
            let Some(wv) = wv else { return Ok(()) };
            let mut src_ptr = PWSTR::null();
            if wv.Source(&mut src_ptr).is_ok() {
                let url = take_pwstr(src_ptr);
                let mut tabs = state_sc.tabs.lock().unwrap();
                if let Some(t) = tabs.iter_mut().find(|t| t.id == tab_sc) {
                    t.url = url;
                }
                drop(tabs);
                let _ = app_sc.emit("tabs-changed", ());
            }
            Ok(())
        }));
        let _ = webview.add_SourceChanged(&sc_handler, &mut token);

        // 5. DocumentTitleChanged
        let state_dt = state.clone();
        let tab_dt = tab_id.clone();
        let app_dt = app.clone();
        let dt_handler = DocumentTitleChangedEventHandler::create(Box::new(move |wv, _args| {
            let Some(wv) = wv else { return Ok(()) };
            let mut title_ptr = PWSTR::null();
            if wv.DocumentTitle(&mut title_ptr).is_ok() {
                let title = take_pwstr(title_ptr);
                let mut tabs = state_dt.tabs.lock().unwrap();
                if let Some(t) = tabs.iter_mut().find(|t| t.id == tab_dt) {
                    if !title.is_empty() {
                        t.title = title;
                    }
                }
                drop(tabs);
                let _ = app_dt.emit("tabs-changed", ());
            }
            Ok(())
        }));
        let _ = webview.add_DocumentTitleChanged(&dt_handler, &mut token);

        // 6. HistoryChanged
        let state_hc = state.clone();
        let tab_hc = tab_id.clone();
        let app_hc = app.clone();
        let hc_handler = HistoryChangedEventHandler::create(Box::new(move |wv, _args| {
            let Some(wv) = wv else { return Ok(()) };
            let mut can_back_b = BOOL::default();
            let _ = wv.CanGoBack(&mut can_back_b);
            let can_back = can_back_b.as_bool();
            let mut can_fwd_b = BOOL::default();
            let _ = wv.CanGoForward(&mut can_fwd_b);
            let can_fwd = can_fwd_b.as_bool();
            {
                let mut tabs = state_hc.tabs.lock().unwrap();
                if let Some(t) = tabs.iter_mut().find(|t| t.id == tab_hc) {
                    t.can_go_back = can_back;
                    t.can_go_forward = can_fwd;
                }
            }
            let _ = app_hc.emit("tabs-changed", ());
            Ok(())
        }));
        let _ = webview.add_HistoryChanged(&hc_handler, &mut token);

        // 6b. Audio playing & Muted live badges
        if let Ok(wv8) = webview.cast::<ICoreWebView2_8>() {
            let state_au = state.clone();
            let tab_au = tab_id.clone();
            let app_au = app.clone();
            let au_handler = IsDocumentPlayingAudioChangedEventHandler::create(Box::new(
                move |w, _| {
                    if let Some(w) = w {
                        if let Ok(w8) = w.cast::<ICoreWebView2_8>() {
                            let mut playing = BOOL::default();
                            if w8.IsDocumentPlayingAudio(&mut playing).is_ok() {
                                let is_playing = playing.as_bool();
                                let mut to_mute: Vec<String> = Vec::new();
                                {
                                    let mut tabs = state_au.tabs.lock().unwrap();
                                    if let Some(t) = tabs.iter_mut().find(|t| t.id == tab_au) {
                                        t.playing_audio = is_playing;
                                    }
                                    if is_playing && state_au.settings.lock().unwrap().focus_mute_background_enabled {
                                        let active_id = state_au.active_tab_id.lock().unwrap().clone();
                                        if active_id.as_deref() == Some(tab_au.as_str()) {
                                            for other in tabs.iter() {
                                                if other.id != tab_au && !other.muted && other.playing_audio {
                                                    to_mute.push(other.id.clone());
                                                }
                                            }
                                        }
                                    }
                                }
                                for oid in to_mute {
                                    set_tab_muted(&app_au, oid, true);
                                }
                                let _ = app_au.emit("tabs-changed", ());
                            }
                        }
                    }
                    Ok(())
                },
            ));
            let _ = wv8.add_IsDocumentPlayingAudioChanged(&au_handler, &mut token);

            let state_mu = state.clone();
            let tab_mu = tab_id.clone();
            let app_mu = app.clone();
            let mu_handler = IsMutedChangedEventHandler::create(Box::new(move |w, _| {
                if let Some(w) = w {
                    if let Ok(w8) = w.cast::<ICoreWebView2_8>() {
                        let mut muted = BOOL::default();
                        if w8.IsMuted(&mut muted).is_ok() {
                            let mut tabs = state_mu.tabs.lock().unwrap();
                            if let Some(t) = tabs.iter_mut().find(|t| t.id == tab_mu) {
                                t.muted = muted.as_bool();
                            }
                            drop(tabs);
                            let _ = app_mu.emit("tabs-changed", ());
                        }
                    }
                }
                Ok(())
            }));
            let _ = wv8.add_IsMutedChanged(&mu_handler, &mut token);
        }

        // 7. WebMessageReceived (strictly scoped messages + NATIVE WebView2 source origin verification)
        let state_wm = state.clone();
        let tab_wm = tab_id.clone();
        let app_wm = app.clone();
        let mid_tok_wm = middle_token.clone();
        let wm_handler = WebMessageReceivedEventHandler::create(Box::new(move |wv, args| {
            let Some(args) = args else { return Ok(()) };
            let mut src_ptr = PWSTR::null();
            let native_src = if args.Source(&mut src_ptr).is_ok() {
                take_pwstr(src_ptr)
            } else {
                String::new()
            };
            let native_origin = extract_http_origin(&native_src);

            let mut msg_ptr = PWSTR::null();
            if args.TryGetWebMessageAsString(&mut msg_ptr).is_err() {
                return Ok(());
            }
            let raw = take_pwstr(msg_ptr);
            let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
                return Ok(());
            };
            let msg_type = val.get("type").and_then(|v| v.as_str()).unwrap_or("");
            match msg_type {
                "moon_transfer_active" => {
                    let active = val.get("active").and_then(|v| v.as_bool()).unwrap_or(false);
                    state_wm.set_tab_transfer_active(&tab_wm, active);
                    if active {
                        let _ = crate::sys_monitor::set_self_tree_efficiency_mode(false);
                    }
                    return Ok(());
                }
                "moon_login_submit" => {
                    if incognito {
                        return Ok(());
                    }
                    // Security: ALWAYS use authentic native WebView2 source origin, never JS-supplied origin
                    let Some(origin) = native_origin else {
                        return Ok(());
                    };
                    let username = val
                        .get("username")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let password = val
                        .get("password")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    if origin.is_empty() || password.is_empty() {
                        return Ok(());
                    }
                    let already_saved = state_wm
                        .vault
                        .lock()
                        .unwrap()
                        .has_exact_credential(&origin, &username, &password);
                    if !already_saved {
                        state_wm
                            .last_detected_login_origin
                            .lock()
                            .unwrap()
                            .replace(origin.clone());
                        let domain = crate::vault::normalize_domain(&origin);
                        let _ = app_wm.emit(
                            "save-password-prompt",
                            SavePasswordPromptEvent {
                                origin,
                                domain,
                                username,
                                password,
                            },
                        );
                    }
                }
                "moon_autofill_ready" => {
                    // Security: never autofill in private tabs, when the user disabled password autofill,
                    // or without a recent real (hardware) mouse/keyboard input. Page script can call the
                    // bridge directly, and a password written into the DOM is readable by that page.
                    if incognito || state_wm.is_ghost_window {
                        return Ok(());
                    }
                    if !state_wm.settings.lock().unwrap().password_autofill_enabled {
                        return Ok(());
                    }
                    if !autofill_user_gesture_recent() {
                        return Ok(());
                    }
                    // Security: prevent cross-origin credential theft by strictly using native WebView2 source origin
                    let Some(origin) = native_origin else {
                        return Ok(());
                    };
                    let matches = state_wm.vault.lock().unwrap().find_for_origin(&origin);
                    if let Some(first) = matches.first() {
                        if let Some(wv) = wv {
                            let js = build_autofill_js(&first.username, &first.password);
                            let hjs = HSTRING::from(js.as_str());
                            let _ = wv.ExecuteScript(&hjs, None);
                        }
                    }
                }
                "moon_element_zapped" => {
                    if let Some(origin) = native_origin {
                        if let Some(host) = extract_host(&origin) {
                            let sel = val.get("selector").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                            if !sel.is_empty() && sel.len() <= 256 && crate::adblock_engine::is_safe_css_selector(&sel) {
                                {
                                    let mut map = state_wm.custom_cosmetic_rules.lock().unwrap();
                                    let entry = map.entry(host).or_default();
                                    if !entry.contains(&sel) && entry.len() < 100 {
                                        entry.push(sel);
                                    }
                                }
                                state_wm.persist();
                                let _ = app_wm.emit("tabs-changed", ());
                            }
                        }
                    }
                }
                "moon_reader_prefs" => {
                    let mut changed = false;
                    {
                        let mut s = state_wm.settings.lock().unwrap();
                        if let Some(sz) = val.get("font_size").and_then(|v| v.as_u64()) {
                            let clamped = (sz as u32).clamp(13, 28);
                            if s.reader_font_size != clamped { s.reader_font_size = clamped; changed = true; }
                        }
                        if let Some(w) = val.get("width").and_then(|v| v.as_str()) {
                            if matches!(w, "narrow" | "medium" | "wide") && s.reader_width != w {
                                s.reader_width = w.to_string(); changed = true;
                            }
                        }
                        if let Some(f) = val.get("font").and_then(|v| v.as_str()) {
                            if matches!(f, "sans" | "serif" | "mono") && s.reader_font != f {
                                s.reader_font = f.to_string(); changed = true;
                            }
                        }
                        if let Some(theme) = val.get("theme").and_then(|v| v.as_str()) {
                            if matches!(theme, "night" | "sepia" | "paper") && s.reader_theme != theme {
                                s.reader_theme = theme.to_string(); changed = true;
                            }
                        }
                        if let Some(spacing) = val.get("spacing").and_then(|v| v.as_str()) {
                            if matches!(spacing, "compact" | "normal" | "relaxed") && s.reader_spacing != spacing {
                                s.reader_spacing = spacing.to_string(); changed = true;
                            }
                        }
                    }
                    if changed {
                        state_wm.persist();
                    }
                }
                "moon_pip_result" => {
                    let found = val.get("found").and_then(|v| v.as_bool()).unwrap_or(false);
                    let active = val.get("active").and_then(|v| v.as_bool()).unwrap_or(false);
                    let _ = app_wm.emit("pip-status", serde_json::json!({ "found": found, "active": active }));
                }
                "moon_fp_blocked" => {
                    let mut tabs = state_wm.tabs.lock().unwrap();
                    if let Some(t) = tabs.iter_mut().find(|t| t.id == tab_wm) {
                        t.fingerprinters_blocked = t.fingerprinters_blocked.saturating_add(1);
                        t.blocked_count = t.blocked_count.saturating_add(1);
                    }
                    drop(tabs);
                    emit_tabs_changed_throttled(&app_wm);
                }
                "moon_cookie_banner_blocked" => {
                    let mut tabs = state_wm.tabs.lock().unwrap();
                    if let Some(t) = tabs.iter_mut().find(|t| t.id == tab_wm) {
                        t.cookie_banners_blocked = t.cookie_banners_blocked.saturating_add(1);
                        t.blocked_count = t.blocked_count.saturating_add(1);
                    }
                    drop(tabs);
                    emit_tabs_changed_throttled(&app_wm);
                }
                "moon_find_result" => {
                    let _ = app_wm.emit("find-result", val);
                }
                "moon_middle_link" => {
                    // Security: only this WebView's injected middle-click script knows its token
                    // (other tabs have different tokens), and the native side also requires a real,
                    // recent middle-button press.
                    let url = val.get("url").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let tok = val.get("token").and_then(|v| v.as_str());
                    // Security: valid per-WebView token + http(s) URL first, then claim exactly one
                    // native middle-button gesture (one real click authorizes at most one tab).
                    if middle_link_request_valid(tok, &mid_tok_wm, &url) && claim_middle_button_gesture() {
                        handle_middle_click_link(&app_wm, &state_wm, &tab_wm, &url);
                    }
                }
                "moon_menu_dismiss" => {
                    let _ = app_wm.emit("page-menu-dismiss", ());
                }
                "moon_selection_translated" => {
                    let _ = app_wm.emit("moon-selection-translated", val);
                }
                "moon_translate_status" => {
                    let _ = app_wm.emit(
                        "translate-status",
                        serde_json::json!({
                            "tab_id": tab_wm.clone(),
                            "status": val.get("status").and_then(|v| v.as_str()).unwrap_or(""),
                            "detail": val.get("detail").and_then(|v| v.as_str()).unwrap_or(""),
                        }),
                    );
                }
                "moon_verify_probe" => {
                    if std::env::var("MOON_LIVE_VERIFY_OUT").is_ok()
                        || std::env::var("MOON_PRIVACY_VERIFY_OUT").is_ok()
                        || std::env::var("MOON_GHOST_VERIFY_OUT").is_ok()
                        || std::env::var("MOON_SECURITY_VERIFY_OUT").is_ok()
                        || std::env::var("MOON_BENCH_OUT").is_ok()
                    {
                        state_wm.last_verify_probe.lock().unwrap().replace(val);
                    }
                }
                _ => {}
            }
            Ok(())
        }));
        let _ = webview.add_WebMessageReceived(&wm_handler, &mut token);

        // 7b. Right-click menu: replace the small native page menu with the roomy dark HTML menu in the toolbar UI.
        // Target details (link, image, selection, editable) are forwarded with the click position.
        if let Ok(wv11) = webview.cast::<ICoreWebView2_11>() {
            let app_cm = app.clone();
            let tab_cm = tab_id.clone();
            let cm_handler = ContextMenuRequestedEventHandler::create(Box::new(move |wv, args| {
                let Some(args) = args else { return Ok(()) };
                let Ok(target) = args.ContextMenuTarget() else { return Ok(()) };
                let mut b = BOOL::default();
                let link = if target.HasLinkUri(&mut b).is_ok() && b.as_bool() {
                    let mut p = PWSTR::null();
                    if target.LinkUri(&mut p).is_ok() { take_pwstr(p) } else { String::new() }
                } else {
                    String::new()
                };
                let mut b2 = BOOL::default();
                let selection = if target.HasSelection(&mut b2).is_ok() && b2.as_bool() {
                    let mut p = PWSTR::null();
                    if target.SelectionText(&mut p).is_ok() { take_pwstr(p) } else { String::new() }
                } else {
                    String::new()
                };
                let mut b3 = BOOL::default();
                let src = if target.HasSourceUri(&mut b3).is_ok() && b3.as_bool() {
                    let mut p = PWSTR::null();
                    if target.SourceUri(&mut p).is_ok() { take_pwstr(p) } else { String::new() }
                } else {
                    String::new()
                };
                let mut page_ptr = PWSTR::null();
                let page_url = if target.PageUri(&mut page_ptr).is_ok() { take_pwstr(page_ptr) } else { String::new() };
                let mut editable = BOOL::default();
                let _ = target.IsEditable(&mut editable);
                let mut kind_v = COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_PAGE;
                let _ = target.Kind(&mut kind_v);
                let kind = if kind_v == COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_IMAGE {
                    "image"
                } else if kind_v == COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_VIDEO {
                    "video"
                } else if kind_v == COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_AUDIO {
                    "audio"
                } else {
                    "page"
                };
                let (mut can_back, mut can_forward) = (false, false);
                if let Some(w) = wv.as_ref() {
                    let mut cb = BOOL::default();
                    let mut cf = BOOL::default();
                    {
                        if w.CanGoBack(&mut cb).is_ok() { can_back = cb.as_bool(); }
                        if w.CanGoForward(&mut cf).is_ok() { can_forward = cf.as_bool(); }
                    }
                }
                // Location is in physical pixels relative to the page view; convert to toolbar CSS pixels.
                let mut pt = windows::Win32::Foundation::POINT::default();
                let _ = args.Location(&mut pt);
                let (hx, hy, scale) = HOST.with(|h| {
                    let host = h.borrow();
                    let r = compute_rect(&host);
                    (r.left, r.top, if host.scale_factor > 0.1 { host.scale_factor } else { 1.0 })
                });
                let x = (hx as f64 + pt.x as f64) / scale;
                let y = (hy as f64 + pt.y as f64) / scale;
                let page_x = (pt.x as f64 / scale).round() as i32;
                let page_y = (pt.y as f64 / scale).round() as i32;
                let _ = args.SetHandled(true);
                let sel: String = selection.chars().take(2000).collect();
                let _ = app_cm.emit(
                    "page-context-menu",
                    serde_json::json!({
                        "tab_id": tab_cm,
                        "x": x,
                        "y": y,
                        "page_x": page_x,
                        "page_y": page_y,
                        "link": link,
                        "src": src,
                        "kind": kind,
                        "selection": sel,
                        "editable": editable.as_bool(),
                        "page_url": page_url,
                        "can_back": can_back,
                        "can_forward": can_forward,
                    }),
                );
                Ok(())
            }));
            let mut tok_cm = 0i64;
            let _ = wv11.add_ContextMenuRequested(&cm_handler, &mut tok_cm);
        }

        // 7b. Links middle-clicked inside embedded frames: frame messages never reach the page's
        // own WebMessageReceived, so without this the click would be swallowed. Frames are only
        // allowed the two link/menu messages, nothing else from the page protocol.
        if let Ok(wv4) = webview.cast::<ICoreWebView2_4>() {
            let app_fr = app.clone();
            let state_fr = state.clone();
            let tab_fr = tab_id.clone();
            let mid_tok_fr = middle_token.clone();
            let fr_handler = FrameCreatedEventHandler::create(Box::new(move |_wv, args| {
                let Some(frame) = args.and_then(|a| a.Frame().ok()) else { return Ok(()) };
                let Ok(frame2) = frame.cast::<ICoreWebView2Frame2>() else { return Ok(()) };
                remember_frame(&tab_fr, &frame2);
                let (app_fm, state_fm, tab_fm) = (app_fr.clone(), state_fr.clone(), tab_fr.clone());
                let mid_tok_fm = mid_tok_fr.clone();
                let fm_handler = FrameWebMessageReceivedEventHandler::create(Box::new(move |_f, args| {
                    let Some(args) = args else { return Ok(()) };
                    let mut msg_ptr = PWSTR::null();
                    if args.TryGetWebMessageAsString(&mut msg_ptr).is_err() {
                        return Ok(());
                    }
                    let raw = take_pwstr(msg_ptr);
                    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else { return Ok(()) };
                    match val.get("type").and_then(|v| v.as_str()).unwrap_or("") {
                        "moon_middle_link" => {
                            // Security: same token + native middle-button gesture check as the page handler.
                            let url = val.get("url").and_then(|v| v.as_str()).unwrap_or("").to_string();
                            let tok = val.get("token").and_then(|v| v.as_str());
                            // Security: valid per-WebView token + http(s) URL first, then claim exactly one
                            // native middle-button gesture (one real click authorizes at most one tab).
                            if middle_link_request_valid(tok, &mid_tok_fm, &url) && claim_middle_button_gesture() {
                                handle_middle_click_link(&app_fm, &state_fm, &tab_fm, &url);
                            }
                        }
                        "moon_menu_dismiss" => {
                            let _ = app_fm.emit("page-menu-dismiss", ());
                        }
                        _ => {}
                    }
                    Ok(())
                }));
                let mut tok = 0i64;
                let _ = frame2.add_WebMessageReceived(&fm_handler, &mut tok);
                Ok(())
            }));
            let mut tok_fr = 0i64;
            let _ = wv4.add_FrameCreated(&fr_handler, &mut tok_fr);
        }

        // 8. NewWindowRequested -> open in new MoonBrowser tab (ALWAYS stays inside Ghost Window Tor env!)
        let state_nw = state.clone();
        let app_nw = app.clone();
        let tab_nw = tab_id.clone();
        let nw_handler = NewWindowRequestedEventHandler::create(Box::new(move |wv, args| {
            let Some(args) = args else { return Ok(()) };
            let mut uri_ptr = PWSTR::null();
            if args.Uri(&mut uri_ptr).is_ok() {
                let uri = take_pwstr(uri_ptr);
                if is_blocked_navigation_scheme(&uri) {
                    let _ = args.SetHandled(true);
                    return Ok(());
                }
                let opener_url = wv
                    .and_then(|w| {
                        let mut src_ptr = PWSTR::null();
                        w.Source(&mut src_ptr).ok().map(|_| take_pwstr(src_ptr))
                    })
                    .unwrap_or_default();
                let block_popunders = state_nw.settings.lock().unwrap().block_popunders;
                if block_popunders && crate::popup_guard::should_block_popup(&uri, &opener_url, &state_nw.adblock) {
                    let _ = args.SetHandled(true);
                    return Ok(());
                }
                // Security: while the popup blocker is on, refuse popups that WebView2 reports were not
                // opened by a real user gesture (script window.open on load/timers). Fail closed if the
                // flag cannot be read.
                if block_popunders {
                    let mut user_initiated = BOOL::default();
                    let initiated = args.IsUserInitiated(&mut user_initiated).is_ok() && user_initiated.as_bool();
                    if !initiated {
                        let _ = args.SetHandled(true);
                        return Ok(());
                    }
                }
                {
                    // Empty URI (window.open() then document.write) still becomes a managed tab,
                    // so no unmanaged popup can escape the profile or the Ghost Tor environment.
                    let (meta_url, popup_private) = popup_tab_profile(&uri, state_nw.is_ghost_window, incognito);
                    // Sized window.open() popups (sign-in flows) always come to front; plain
                    // new-tab requests (target=_blank, middle-click) follow the user's setting.
                    let is_sized_popup = args
                        .WindowFeatures()
                        .ok()
                        .map(|f| {
                            let mut has = BOOL::default();
                            f.HasSize(&mut has).is_ok() && has.as_bool()
                        })
                        .unwrap_or(false);
                    let background = !is_sized_popup
                        && !uri.is_empty()
                        && !state_nw.settings.lock().unwrap().switch_to_new_tabs;
                    let new_id = if background {
                        state_nw.create_tab_meta_background(meta_url.clone(), popup_private)
                    } else {
                        state_nw.create_tab_meta(meta_url.clone(), popup_private, false)
                    };
                    state_nw.inherit_container(&new_id, &tab_nw);
                    // Keep window.opener: defer the request and hand the new tab's WebView
                    // (same environment + same profile as the opener) back via SetNewWindow.
                    if let Ok(deferral) = args.GetDeferral() {
                        HOST.with(|h| {
                            h.borrow_mut()
                                .pending_popups
                                .insert(new_id.clone(), (args.clone(), deferral));
                        });
                    } else {
                        let _ = args.SetHandled(true);
                    }
                    let _ = app_nw.emit("tabs-changed", ());
                    if background {
                        create_tab_controller(app_nw.clone(), state_nw.clone(), new_id, meta_url, popup_private);
                    } else {
                        activate_tab(&app_nw, state_nw.clone(), new_id);
                    }
                }
            }
            Ok(())
        }));
        let _ = webview.add_NewWindowRequested(&nw_handler, &mut token);

        // 8b. window.close() from a script-opened popup -> close that tab in the UI
        let app_wc = app.clone();
        let tid_wc = tab_id.clone();
        let wc_handler = WindowCloseRequestedEventHandler::create(Box::new(move |_wv, _| {
            let _ = app_wc.emit("popup-close-request", tid_wc.clone());
            Ok(())
        }));
        let _ = webview.add_WindowCloseRequested(&wc_handler, &mut token);

        // 9. DownloadStarting -> block dangerous executable/script downloads with warning, track Pause / Resume / Cancel
        if let Ok(wv4) = webview.cast::<ICoreWebView2_4>() {
            let state_dl = state.clone();
            let app_dl = app.clone();
            let tab_dl = tab_id.clone();
            let dl_handler = DownloadStartingEventHandler::create(Box::new(move |wv, args| {
                let Some(args) = args else { return Ok(()) };
                // MoonBrowser draws its own download toast / Downloads list, so hide WebView2's
                // built-in "Downloads" flyout on every path (including the deferred "Save as"
                // prompt and early exits). Handled only hides the default UI; the download
                // itself keeps going unless it is explicitly cancelled below.
                let _ = args.SetHandled(true);
                close_default_download_dialog(wv.as_ref());
                let Ok(op) = args.DownloadOperation() else {
                    return Ok(());
                };
                let mut uri_ptr = PWSTR::null();
                let url = if op.Uri(&mut uri_ptr).is_ok() {
                    take_pwstr(uri_ptr)
                } else {
                    String::new()
                };
                let mut path_ptr = PWSTR::null();
                let raw_path = if args.ResultFilePath(&mut path_ptr).is_ok() {
                    take_pwstr(path_ptr)
                } else {
                    String::new()
                };
                let raw_filename = std::path::Path::new(&raw_path)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("download");
                let filename = sanitize_download_filename(raw_filename);

                // Block file:// or non-web download URLs
                if is_blocked_navigation_scheme(&url) {
                    let _ = args.SetCancel(true);
                    let _ = args.SetHandled(true);
                    return Ok(());
                }

                // Dangerous download guard (.exe/.scr/.bat/.cmd/.msi/.ps1/.vbs/.iso/etc. + RLO spoofing)
                if is_dangerous_download_filename(&filename)
                    && !state_dl.is_download_approved(&url)
                {
                    let _ = args.SetCancel(true);
                    let _ = args.SetHandled(true);
                    let host = extract_host(&url).unwrap_or_else(|| "unknown site".to_string());
                    state_dl
                        .last_dangerous_download
                        .lock()
                        .unwrap()
                        .replace(filename.clone());
                    let _ = app_dl.emit(
                        "dangerous-download-warning",
                        DangerousDownloadWarningEvent {
                            tab_id: tab_dl.clone(),
                            url,
                            filename,
                            host,
                        },
                    );
                    return Ok(());
                }

                let (dl_base, ask) = {
                    let st = state_dl.settings.lock().unwrap();
                    (crate::state::effective_download_dir(&st), st.ask_download_location && !state_dl.is_ghost_window)
                };

                if ask {
                    // Ask where to save: defer the download, show a native Save dialog off the UI thread.
                    let Ok(deferral) = args.GetDeferral() else {
                        return Ok(());
                    };
                    let key = uuid::Uuid::new_v4().to_string();
                    HOST.with(|h| {
                        h.borrow_mut().pending_dl_asks.insert(
                            key.clone(),
                            (args.clone(), deferral, op.clone(), url.clone(), filename.clone()),
                        );
                    });
                    let app_ask = app_dl.clone();
                    let state_ask = state_dl.clone();
                    let fname = filename.clone();
                    std::thread::spawn(move || {
                        use tauri_plugin_dialog::DialogExt;
                        let picked = app_ask
                            .dialog()
                            .file()
                            .set_directory(&dl_base)
                            .set_file_name(&fname)
                            .blocking_save_file()
                            .and_then(|fp| fp.into_path().ok());
                        let app_main = app_ask.clone();
                        let _ = app_ask.run_on_main_thread(move || {
                            finish_download_ask(&app_main, &state_ask, &key, picked);
                        });
                    });
                    return Ok(());
                }

                // Sandbox every download strictly inside the chosen download folder with sanitized name
                let path = if let Some(safe_dest) = sandboxed_download_path(&filename, &dl_base) {
                    let s = safe_dest.to_string_lossy().to_string();
                    let hs = HSTRING::from(s.as_str());
                    let _ = args.SetResultFilePath(&hs);
                    s
                } else {
                    raw_path
                };

                let _ = args.SetHandled(true);
                register_webview2_download(&app_dl, &state_dl, &op, url, filename, path, false);
                Ok(())
            }));
            let _ = wv4.add_DownloadStarting(&dl_handler, &mut token);
        }

        // 9a. Belt and braces: if WebView2 ever opens its default Downloads flyout anyway
        // (e.g. downloads that skip DownloadStarting), close it right away so it cannot
        // sit on top of MoonBrowser's own download toast.
        if let Ok(wv9) = webview.cast::<ICoreWebView2_9>() {
            let dlg_handler = IsDefaultDownloadDialogOpenChangedEventHandler::create(Box::new(move |wv, _| {
                close_default_download_dialog(wv.as_ref());
                Ok(())
            }));
            let mut tok_dlg = 0i64;
            let _ = wv9.add_IsDefaultDownloadDialogOpenChanged(&dlg_handler, &mut tok_dlg);
        }

        // 9b. PermissionRequested -> Explicitly deny silent clipboard-read access by websites
        let perm_handler = PermissionRequestedEventHandler::create(Box::new(move |_wv, args| {
            if let Some(args) = args {
                let mut kind = webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_PERMISSION_KIND_UNKNOWN_PERMISSION;
                if args.PermissionKind(&mut kind).is_ok()
                    && kind == COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ
                {
                    let _ = args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY);
                }
            }
            Ok(())
        }));
        let _ = webview.add_PermissionRequested(&perm_handler, &mut token);

        // 10. ProcessFailed -> Native zero-polling tab hang & renderer crash detection (no telemetry)
        let state_pf = state.clone();
        let tab_pf = tab_id.clone();
        let app_pf = app.clone();
        let pf_handler = ProcessFailedEventHandler::create(Box::new(move |_wv, args| {
            let Some(args) = args else { return Ok(()) };
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND(0);
            if args.ProcessFailedKind(&mut kind).is_err() {
                return Ok(());
            }
            let event_kind = if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE
            {
                Some("hung")
            } else if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED
                || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED
            {
                Some("crashed")
            } else if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED {
                state_pf.autosave_if_dirty();
                Some("browser_crashed")
            } else {
                None
            };

            if let Some(k) = event_kind {
                let (url, title) = {
                    let tabs = state_pf.tabs.lock().unwrap();
                    tabs.iter()
                        .find(|t| t.id == tab_pf)
                        .map(|t| (t.url.clone(), t.title.clone()))
                        .unwrap_or_default()
                };
                let _ = app_pf.emit(
                    "tab-hang-warning",
                    crate::crash_safety::TabHangEvent {
                        tab_id: tab_pf.clone(),
                        url,
                        title,
                        kind: k.to_string(),
                    },
                );
            }
            Ok(())
        }));
        let _ = webview.add_ProcessFailed(&pf_handler, &mut token);
    }
}


#[inline]
fn is_file_scheme(url: &str) -> bool {
    let t = url.trim_start();
    t.len() >= 5 && t.as_bytes()[..5].eq_ignore_ascii_case(b"file:")
}

#[inline]
fn is_non_network_inline_scheme(url: &str) -> bool {
    let b = url.as_bytes();
    (b.len() >= 5 && b[..5].eq_ignore_ascii_case(b"data:"))
        || (b.len() >= 5 && b[..5].eq_ignore_ascii_case(b"blob:"))
        || (b.len() >= 6 && b[..6].eq_ignore_ascii_case(b"about:"))
}

#[inline]
fn contains_ascii_ci(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || haystack.len() < needle.len() {
        return false;
    }
    haystack
        .windows(needle.len())
        .any(|w| w.eq_ignore_ascii_case(needle))
}

/// Zero-allocation case-insensitive check for ad/tracker tokens on first-party requests.
fn has_suspicious_first_party_token(url: &str) -> bool {
    const TOKENS: &[&[u8]] = &[
        b"ad", b"track", b"pixel", b"beacon", b"telemetry", b"analytic",
        b"metric", b"collect", b"banner", b"sponsor", b"promo", b"consent",
        b"cookie", b"fingerprint", b"fpjs", b"callout",
    ];
    let bytes = url.as_bytes();
    TOKENS.iter().any(|t| contains_ascii_ci(bytes, t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_chrome_desktop_ua_from_webview2_version() {
        let edge_ua = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/145.0.0.0 Safari/537.36 Edg/145.0.3800.70";
        let ua = build_desktop_chrome_ua(edge_ua, Some("145.0.3800.70"));
        assert_eq!(
            ua,
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/145.0.0.0 Safari/537.36"
        );
        assert!(!ua.contains("Edg"));
        assert!(!ua.contains("WebView"));

        let ua2 = build_desktop_chrome_ua("", Some("138.0.3351.83"));
        assert!(ua2.contains("Chrome/138.0.0.0"));
    }

    #[test]
    fn ua_override_matches_chrome_and_hides_webview() {
        let ua = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Safari/537.36";
        let json = chrome_ua_override_json(ua, Some("159.0.3405.86"));
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["userAgent"], ua);
        let brands: Vec<String> = v["userAgentMetadata"]["brands"].as_array().unwrap()
            .iter().map(|b| b["brand"].as_str().unwrap().to_string()).collect();
        assert_eq!(brands.len(), 3);
        assert!(brands.contains(&"Google Chrome".to_string()));
        assert!(brands.contains(&"Chromium".to_string()));
        assert!(brands.contains(&"Not/A)Brand".to_string()));
        assert!(!json.contains("Edge") && !json.contains("WebView"));
        assert_eq!(v["userAgentMetadata"]["fullVersion"], "159.0.3405.86");
    }

    #[test]
    fn sanitizes_edge_client_hints_brands() {
        let ch = "\"Microsoft Edge\";v=\"158\", \"Chromium\";v=\"158\", \"Not.A/Brand\";v=\"24\", \"Microsoft Edge WebView2\";v=\"158\"";
        let clean = sanitize_client_hints_brand(ch).unwrap();
        assert_eq!(
            clean,
            "\"Google Chrome\";v=\"158\", \"Chromium\";v=\"158\", \"Not.A/Brand\";v=\"24\""
        );
        assert!(!clean.contains("Microsoft Edge"));
        assert!(!clean.contains("WebView"));
    }

    #[test]
    fn popups_inherit_opener_profile_and_stay_in_ghost() {
        let g = "https://accounts.google.com/o/oauth2/v2/auth?client_id=x";
        assert_eq!(popup_tab_profile(g, false, false), (g.to_string(), false));
        assert_eq!(popup_tab_profile(g, false, true).1, true);
        assert_eq!(popup_tab_profile(g, true, false).1, true, "Ghost popups must never fall back to a normal profile");
        assert_eq!(popup_tab_profile("", true, false), ("about:blank".to_string(), true));
        // A container that falls back to the main engine never shares the normal profile.
        assert_eq!(profile_name_for(false, None), "browsing");
        assert_eq!(profile_name_for(false, Some("work")), "container-work");
        assert_eq!(profile_name_for(true, Some("work")), "incognito");
        assert!(is_blocked_navigation_scheme("javascript:alert(1)"));
        assert!(!is_blocked_navigation_scheme(g));
    }

    #[test]
    fn hardens_download_filenames_and_blocks_rlo_and_schemes() {
        assert_eq!(sanitize_download_filename("../../evil.txt"), "evil.txt");
        assert_eq!(sanitize_download_filename("CON.txt"), "_CON.txt");
        // Right-to-left override (U+202E) spoofing: invoice<RLO>fdp.exe -> invoicefdp.exe (caught as .exe!)
        let rlo = "invoice\u{202E}fdp.exe";
        assert_eq!(sanitize_download_filename(rlo), "invoicefdp.exe");
        assert!(is_dangerous_download_filename(rlo));
        assert!(is_dangerous_download_filename("payload.msix"));
        assert!(is_dangerous_download_filename("disk.iso"));
        assert!(!is_dangerous_download_filename("report.pdf"));

        assert!(is_blocked_navigation_scheme("file:///C:/Windows/win.ini"));
        assert!(is_blocked_navigation_scheme("javascript:alert(1)"));
        assert!(is_blocked_navigation_scheme("data:text/html,<script>alert(1)</script>"));
        assert!(!is_blocked_navigation_scheme("https://example.com"));
        assert_eq!(
            extract_http_origin("https://login.example.com/auth?next=/"),
            Some("https://login.example.com".to_string())
        );
        assert_eq!(extract_http_origin("file:///etc/passwd"), None);
    }

    #[test]
    fn fast_path_request_helpers_match_without_alloc() {
        assert!(is_file_scheme("file:///C:/test.html"));
        assert!(is_file_scheme("  FILE:///etc/passwd"));
        assert!(!is_file_scheme("https://example.com/file:"));
        assert!(is_non_network_inline_scheme("data:image/png;base64,abc"));
        assert!(is_non_network_inline_scheme("BLOB:https://example.com/123"));
        assert!(is_non_network_inline_scheme("about:blank"));
        assert!(!is_non_network_inline_scheme("https://example.com/app.js"));
        assert!(has_suspicious_first_party_token("https://example.com/Telemetry/v1"));
        assert!(has_suspicious_first_party_token("https://example.com/js/fpjs.min.js"));
        assert!(!has_suspicious_first_party_token("https://example.com/assets/main.bundle.js"));
    }

}

// ---------------------------------------------------------------------------
// HTML menus drawn by the toolbar UI: cut a hole in the page host window so the menu
// (which lives in the toolbar webview underneath) is visible and clickable.
// Coordinates are toolbar CSS pixels.
// ---------------------------------------------------------------------------
/// One HTML menu rectangle in toolbar CSS pixels, with its CSS corner radius.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct MenuHoleRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    #[serde(default)]
    pub radius: f64,
}

pub fn set_menu_hole(
    app: &AppHandle,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    clear: bool,
    holes: Vec<MenuHoleRect>,
) {
    // Prefer the exact per-menu rounded rects; fall back to the legacy single rectangle.
    let mut rects = holes;
    if rects.is_empty() && w > 0.0 && h > 0.0 {
        rects.push(MenuHoleRect { x, y, w, h, radius: 0.0 });
    }
    let _ = app.run_on_main_thread(move || {
        HOST.with(|host_cell| {
            let host = host_cell.borrow();
            let Some(hwnd) = host.tab_host_hwnd else { return };
            unsafe {
                if clear || rects.is_empty() {
                    let _ = windows::Win32::Graphics::Gdi::SetWindowRgn(hwnd, None, true);
                    return;
                }
                let mut rc = RECT::default();
                let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut rc);
                let scale = if host.scale_factor > 0.1 { host.scale_factor } else { 1.0 };
                let r = compute_rect(&host);
                use windows::Win32::Graphics::Gdi::{
                    CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn, RGN_DIFF,
                };
                let full = CreateRectRgn(0, 0, rc.right.max(0), rc.bottom.max(0));
                for m in &rects {
                    if m.w <= 0.0 || m.h <= 0.0 {
                        continue;
                    }
                    let hx1 = (m.x * scale).round() as i32 - r.left;
                    let hy1 = (m.y * scale).round() as i32 - r.top;
                    let hx2 = ((m.x + m.w) * scale).round() as i32 - r.left;
                    let hy2 = ((m.y + m.h) * scale).round() as i32 - r.top;
                    let rad = (m.radius.max(0.0) * scale).round() as i32;
                    // Rounded hole: the page shows right up to the menu's rounded edge (no dark frame,
                    // no square corner patches). CreateRoundRectRgn takes the corner ellipse size.
                    let hole = if rad > 0 {
                        CreateRoundRectRgn(hx1, hy1, hx2 + 1, hy2 + 1, rad * 2, rad * 2)
                    } else {
                        CreateRectRgn(hx1, hy1, hx2, hy2)
                    };
                    let _ = CombineRgn(Some(full), Some(full), Some(hole), RGN_DIFF);
                    let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(hole.0));
                }
                // The system takes ownership of 'full' after SetWindowRgn.
                let _ = SetWindowRgn(hwnd, Some(full), true);
            }
        });
    });
}

/// Run an action chosen from the HTML page menu inside the given tab.
pub fn page_menu_action(app: &AppHandle, state: Arc<SharedState>, tab_id: String, action: String, payload: String) {
    let id = if tab_id.is_empty() {
        state.active_tab_id.lock().unwrap().clone().unwrap_or_default()
    } else {
        tab_id
    };
    match action.as_str() {
        "cut" => eval_in_tab(app, id, "document.execCommand('cut')".to_string()),
        "copy" => eval_in_tab(app, id, "document.execCommand('copy')".to_string()),
        "select_all" => eval_in_tab(app, id, "document.execCommand('selectAll')".to_string()),
        "paste" => {
            let id2 = id.clone();
            let _ = app.run_on_main_thread(move || {
                HOST.with(|h| {
                    let host = h.borrow();
                    if let Some(tc) = host.tabs.get(&id2) {
                        unsafe {
                            let _ = tc.controller.MoveFocus(webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
                        }
                    }
                });
                unsafe {
                    use windows::Win32::UI::Input::KeyboardAndMouse::{keybd_event, KEYEVENTF_KEYUP};
                    keybd_event(0x11, 0, Default::default(), 0);
                    keybd_event(0x56, 0, Default::default(), 0);
                    keybd_event(0x56, 0, KEYEVENTF_KEYUP, 0);
                    keybd_event(0x11, 0, KEYEVENTF_KEYUP, 0);
                }
            });
        }
        "inspect" | "console" => {
            let panel_tab = if action == "console" { "console" } else { "elements" };
            let mut coords: Option<(i32, i32)> = None;
            if action == "inspect" && !payload.is_empty() {
                let mut parts = payload.split(',');
                if let (Some(xs), Some(ys)) = (parts.next(), parts.next()) {
                    if let (Ok(px), Ok(py)) = (xs.trim().parse::<i32>(), ys.trim().parse::<i32>()) {
                        coords = Some((px, py));
                    }
                }
            }
            let _ = app.emit(
                "devtools-open-request",
                serde_json::json!({
                    "tab_id": id,
                    "panel_tab": panel_tab,
                    "x": coords.map(|c| c.0),
                    "y": coords.map(|c| c.1),
                }),
            );
        }
        "save_as" => {
            let _ = app.run_on_main_thread(move || {
                HOST.with(|h| {
                    let host = h.borrow();
                    if let Some(tc) = host.tabs.get(&id) {
                        unsafe {
                            if let Ok(wv25) = tc.webview.cast::<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_25>() {
                                let handler = webview2_com::ShowSaveAsUICompletedHandler::create(Box::new(|_, _| Ok(())));
                                let _ = wv25.ShowSaveAsUI(&handler);
                            }
                        }
                    }
                });
            });
        }
        "view_source" => {
            let (url, incog) = {
                let tabs = state.tabs.lock().unwrap();
                tabs.iter().find(|t| t.id == id).map(|t| (t.url.clone(), t.incognito)).unwrap_or_default()
            };
            if url.starts_with("http://") || url.starts_with("https://") {
                let nid = state.create_tab_meta(format!("view-source:{}", url), incog || state.is_ghost_window, false);
                activate_tab(app, state.clone(), nid);
                let _ = app.emit("tabs-changed", ());
            }
        }
        "save_media" => {
            if payload.starts_with("http://") || payload.starts_with("https://") {
                let url_json = serde_json::to_string(&payload).unwrap_or_else(|_| "\"\"".to_string());
                let script = format!(
                    "(function(){{try{{var a=document.createElement('a');a.href={};a.download='';a.rel='noopener';document.body.appendChild(a);a.click();a.remove();}}catch(e){{}}}})()",
                    url_json
                );
                eval_in_tab(app, id, script);
            }
        }
        "copy_image" => {
            let script = r#"(async () => {
  try {
    const img = document.querySelector('img:hover');
    if (!img) return;
    const c = document.createElement('canvas');
    c.width = img.naturalWidth || img.width; c.height = img.naturalHeight || img.height;
    c.getContext('2d').drawImage(img, 0, 0);
    const blob = await new Promise(res => c.toBlob(res, 'image/png'));
    if (blob) await navigator.clipboard.write([new ClipboardItem({ 'image/png': blob })]);
  } catch (e) {
    try {
      const img = document.querySelector('img:hover');
      if (img && img.currentSrc) await navigator.clipboard.writeText(img.currentSrc);
    } catch (_) {}
  }
})()"#;
            eval_in_tab(app, id, script.to_string());
        }
        "translate_selection" => {
            let tl = state.settings.lock().unwrap().translate_target_lang.clone();
            let script = crate::scripts::translate_selection_script(&tl, &payload);
            eval_in_tab(app, id, script);
        }
        _ => {}
    }
}

/// Fresh random 256-bit secret for one WebView's middle-click bridge (inside the script closure).
/// Page scripts can call the WebView2 bridge directly, so moon_middle_link must prove it came
/// from our script by echoing this token. Each tab gets its own, so a token leaked from one tab
/// is useless in another.
fn new_middle_click_token() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The middle-click script with this WebView's token baked into its closed IIFE.
pub fn middle_click_script(token: &str) -> String {
    MIDDLE_CLICK_SCRIPT.replace("__MOON_MIDDLE_TOKEN__", token)
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn middle_link_url_ok(url: &str) -> bool {
    let url = url.trim();
    (url.starts_with("http://") || url.starts_with("https://")) && url.len() <= 8192
}

/// Pure policy for a moon_middle_link bridge message: exact token match, http(s) URL, and a
/// browser-verified recent middle-button press.
fn middle_link_allowed(token: Option<&str>, expected: &str, url: &str, gesture_recent: bool) -> bool {
    let Some(token) = token else { return false };
    if expected.is_empty() || !ct_eq(token.as_bytes(), expected.as_bytes()) {
        return false;
    }
    gesture_recent && middle_link_url_ok(url)
}

const MIDDLE_GESTURE_WINDOW_MS: u64 = 1500;

fn middle_clock_ms() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64 + 1
}

static LAST_MIDDLE_INPUT_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Monotonic count of real middle-button presses; each press can authorize one middle-click tab.
static MIDDLE_GESTURE_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Gestures already used by accepted moon_middle_link messages.
static MIDDLE_GESTURE_CONSUMED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static MIDDLE_HOOK_OK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Records native middle-button presses/releases seen by this process (low-level mouse hook), so a
/// page cannot fake the gesture from script.
unsafe extern "system" fn middle_mouse_hook(
    code: i32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_MBUTTONDBLCLK, WM_MBUTTONDOWN, WM_MBUTTONUP,
        WM_NCMBUTTONDBLCLK, WM_RBUTTONDBLCLK, WM_RBUTTONDOWN,
        WM_NCMBUTTONDOWN, WM_NCMBUTTONUP,
    };
    if code >= 0 {
        let msg = wparam.0 as u32;
        let press = matches!(msg, WM_MBUTTONDOWN | WM_MBUTTONDBLCLK | WM_NCMBUTTONDOWN | WM_NCMBUTTONDBLCLK);
        let release = matches!(msg, WM_MBUTTONUP | WM_NCMBUTTONUP);
        if press || release {
            LAST_MIDDLE_INPUT_MS.store(middle_clock_ms(), std::sync::atomic::Ordering::Relaxed);
        }
        if press {
            // A double-click's second press arrives as WM_MBUTTONDBLCLK, so it counts as its own gesture.
            MIDDLE_GESTURE_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
        // Real (not SendInput-injected) button presses count as user gestures for password autofill.
        if matches!(
            msg,
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_RBUTTONDBLCLK | WM_MBUTTONDOWN | WM_MBUTTONDBLCLK
        ) && lparam.0 != 0
        {
            let info = &*(lparam.0 as *const windows::Win32::UI::WindowsAndMessaging::MSLLHOOKSTRUCT);
            if info.flags & windows::Win32::UI::WindowsAndMessaging::LLMHF_INJECTED == 0 {
                LAST_USER_INPUT_MS.store(middle_clock_ms(), std::sync::atomic::Ordering::Relaxed);
            }
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

/// Time of the last real (non-injected) mouse button press or key press seen by the low-level hooks.
static LAST_USER_INPUT_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static KEYBOARD_HOOK_OK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
const AUTOFILL_GESTURE_WINDOW_MS: u64 = 5000;

/// Records real keyboard presses so password autofill can require a recent user gesture.
unsafe extern "system" fn user_keyboard_hook(
    code: i32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, KBDLLHOOKSTRUCT, LLKHF_INJECTED, WM_KEYDOWN, WM_SYSKEYDOWN,
    };
    if code >= 0 && lparam.0 != 0 {
        let msg = wparam.0 as u32;
        if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
            let info = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
            if info.flags.0 & LLKHF_INJECTED.0 == 0 {
                LAST_USER_INPUT_MS.store(middle_clock_ms(), std::sync::atomic::Ordering::Relaxed);
            }
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

/// Pure rule: a gesture timestamp exists and is within the autofill window.
fn gesture_within(now: u64, last: u64, window: u64) -> bool {
    last != 0 && now.saturating_sub(last) <= window
}

/// True only if a low-level hook is installed and a real user input happened recently.
/// Fails closed when neither hook could be installed.
fn autofill_user_gesture_recent() -> bool {
    use std::sync::atomic::Ordering::SeqCst;
    if !MIDDLE_HOOK_OK.load(SeqCst) && !KEYBOARD_HOOK_OK.load(SeqCst) {
        return false;
    }
    gesture_within(
        middle_clock_ms(),
        LAST_USER_INPUT_MS.load(std::sync::atomic::Ordering::Relaxed),
        AUTOFILL_GESTURE_WINDOW_MS,
    )
}

/// Install the middle-button hook eagerly (app startup and before each tab's page scripts are
/// registered) so the very first middle-click is recorded. Message handling never installs it.
pub fn install_middle_mouse_hook() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        let spawned = std::thread::Builder::new()
            .name("moon-middle-gesture".into())
            .spawn(move || {
                use windows::Win32::UI::WindowsAndMessaging::{
                    DispatchMessageW, GetMessageW, SetWindowsHookExW, TranslateMessage, MSG, WH_MOUSE_LL,
                };
                unsafe {
                    // Low-level hooks are dispatched on the thread that installed them, so this
                    // thread just pumps messages.
                    let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(middle_mouse_hook), None, 0);
                    MIDDLE_HOOK_OK.store(hook.is_ok(), std::sync::atomic::Ordering::SeqCst);
                    let kb_hook = SetWindowsHookExW(
                        windows::Win32::UI::WindowsAndMessaging::WH_KEYBOARD_LL,
                        Some(user_keyboard_hook),
                        None,
                        0,
                    );
                    KEYBOARD_HOOK_OK.store(kb_hook.is_ok(), std::sync::atomic::Ordering::SeqCst);
                    let _ = tx.send(());
                    if hook.is_err() && kb_hook.is_err() {
                        return;
                    }
                    let mut msg = MSG::default();
                    while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            });
        if spawned.is_ok() {
            let _ = rx.recv_timeout(std::time::Duration::from_secs(2));
        }
    });
}

/// Pure one-shot rule: returns the updated consumed count if an unused, recent gesture exists.
fn claim_gesture_seq(seq: u64, consumed: u64, recent: bool) -> Option<u64> {
    if recent && seq > consumed {
        Some(consumed + 1)
    } else {
        None
    }
}

/// Claims one real, recent middle-button press for this message. Each press authorizes at most one
/// moon_middle_link, so a single click can never open a burst of tabs.
fn claim_middle_button_gesture() -> bool {
    use std::sync::atomic::Ordering::{Relaxed, SeqCst};
    // Fail closed: if the hook was never installed successfully, no gesture can be verified.
    if !MIDDLE_HOOK_OK.load(SeqCst) {
        return false;
    }
    let now = middle_clock_ms();
    let down_now = unsafe { (GetAsyncKeyState(VK_MBUTTON.0 as i32) as u16 & 0x8000) != 0 };
    let last = LAST_MIDDLE_INPUT_MS.load(Relaxed);
    let recent = down_now || (last != 0 && now.saturating_sub(last) <= MIDDLE_GESTURE_WINDOW_MS);
    loop {
        let consumed = MIDDLE_GESTURE_CONSUMED.load(SeqCst);
        let seq = MIDDLE_GESTURE_SEQ.load(SeqCst);
        let Some(next) = claim_gesture_seq(seq, consumed, recent) else {
            return false;
        };
        if MIDDLE_GESTURE_CONSUMED
            .compare_exchange(consumed, next, SeqCst, SeqCst)
            .is_ok()
        {
            return true;
        }
    }
}

/// Token + URL check without touching the gesture state, so forged messages cannot burn a real click.
fn middle_link_request_valid(token: Option<&str>, expected: &str, url: &str) -> bool {
    middle_link_allowed(token, expected, url, true)
}

/// Middle-click on a link inside a page: open in a background tab (default) or switch to it.
pub fn handle_middle_click_link(app: &AppHandle, state: &Arc<SharedState>, tab_id: &str, url: &str) {
    let url = url.trim().to_string();
    if !(url.starts_with("http://") || url.starts_with("https://")) || url.len() > 8192 {
        return;
    }
    let background = state.settings.lock().unwrap().middle_click_open_in_background;
    let incog = state.is_ghost_window
        || state.tabs.lock().unwrap().iter().find(|t| t.id == tab_id).map(|t| t.incognito).unwrap_or(false);
    if background {
        let nid = state.create_tab_meta_background(url.clone(), incog);
        state.inherit_container(&nid, tab_id);
        {
            let mut tabs = state.tabs.lock().unwrap();
            if let Some(t) = tabs.iter_mut().find(|t| t.id == nid) {
                t.sleeping = true;
            }
        }
        create_tab_controller(app.clone(), state.clone(), nid, url, incog);
    } else {
        let nid = state.create_tab_meta(url, incog, false);
        state.inherit_container(&nid, tab_id);
        activate_tab(app, state.clone(), nid);
    }
    let _ = app.emit("tabs-changed", ());
}

/// Targeted XHR/Fetch URL patterns still inspected by the ad/tracker engine in Normal windows
/// while keeping normal web-app uploads (cloud drives, file hosts, APIs) on the zero-copy fast path.
const AD_TRACKER_XHR_FILTERS: &[&str] = &[
    "*://*.doubleclick.net/*",
    "*://*.googlesyndication.com/*",
    "*://*.googleadservices.com/*",
    "*://*.google-analytics.com/*",
    "*://*.googletagmanager.com/*",
    "*://*.adservice.google.com/*",
    "*://*.adnxs.com/*",
    "*://*.amazon-adsystem.com/*",
    "*://*.facebook.net/*",
    "*://*.hotjar.com/*",
    "*://*.hotjar.io/*",
    "*://*.mixpanel.com/*",
    "*://*.segment.io/*",
    "*://*.segment.com/*",
    "*://*.sentry.io/*",
    "*://*.clarity.ms/*",
    "*://*.taboola.com/*",
    "*://*.outbrain.com/*",
    "*://*.criteo.com/*",
    "*://*.criteo.net/*",
    "*://*.pubmatic.com/*",
    "*://*.rubiconproject.com/*",
    "*://*.openx.net/*",
    "*://*.casalemedia.com/*",
    "*://*.scorecardresearch.com/*",
    "*://*.quantserve.com/*",
    "*://*.adsrvr.org/*",
    "*://*.advertising.com/*",
    "*://*.adroll.com/*",
    "*://*.moatads.com/*",
    "*://*.youtube.com/api/stats/ads*",
    "*://*.youtube.com/pagead/*",
    "*://*.youtube.com/ptracking*",
];

/// Lightweight, zero-idle-overhead detector for active web uploads and long streaming fetches/XHRs.
/// Signals the host only on 0->1 and 1->0 transitions so background-tab suspension and EcoQoS
/// never freeze or throttle an in-progress upload or download.
const TRANSFER_ACTIVITY_SCRIPT: &str = r#"(function () {
  if (window.__moonTransferTracker) return;
  window.__moonTransferTracker = 1;
  var post = window.chrome && window.chrome.webview && window.chrome.webview.postMessage;
  if (!post) return;
  var activeCount = 0;
  var idleTimer = 0;
  var leaseTimer = 0;
  function sendState(on) {
    try { window.chrome.webview.postMessage(JSON.stringify({ type: 'moon_transfer_active', active: !!on })); } catch (_) {}
  }
  function begin() {
    if (idleTimer) { clearTimeout(idleTimer); idleTimer = 0; }
    activeCount++;
    if (activeCount === 1) {
      sendState(true);
      leaseTimer = setInterval(function () {
        if (activeCount > 0) sendState(true);
      }, 60000);
    }
  }
  function end() {
    if (activeCount > 0) activeCount--;
    if (activeCount === 0) {
      if (leaseTimer) { clearInterval(leaseTimer); leaseTimer = 0; }
      if (idleTimer) clearTimeout(idleTimer);
      idleTimer = setTimeout(function () {
        idleTimer = 0;
        if (activeCount === 0) sendState(false);
      }, 5000);
    }
  }
  function isUploadBody(body) {
    if (!body) return false;
    if (typeof Blob !== 'undefined' && body instanceof Blob) return body.size >= 16384;
    if (typeof ArrayBuffer !== 'undefined' && (body instanceof ArrayBuffer || ArrayBuffer.isView(body))) return body.byteLength >= 16384;
    if (typeof FormData !== 'undefined' && body instanceof FormData) return true;
    if (typeof ReadableStream !== 'undefined' && body instanceof ReadableStream) return true;
    if (typeof body === 'string') return body.length >= 32768;
    return false;
  }
  var origFetch = window.fetch;
  if (typeof origFetch === 'function') {
    window.fetch = function (input, init) {
      var method = ((init && init.method) || (input && input.method) || 'GET').toUpperCase();
      var body = init && init.body;
      var immediate = (method === 'PUT' || method === 'POST' || method === 'PATCH') && isUploadBody(body);
      var tracked = false;
      var slowTimer = 0;
      if (immediate) {
        tracked = true;
        begin();
      } else {
        slowTimer = setTimeout(function () {
          slowTimer = 0;
          tracked = true;
          begin();
        }, 1500);
      }
      var done = function () {
        if (slowTimer) { clearTimeout(slowTimer); slowTimer = 0; }
        if (tracked) { tracked = false; end(); }
      };
      try {
        var p = origFetch.apply(this, arguments);
        if (p && typeof p.then === 'function') {
          p.then(function (resp) {
            if (resp && resp.body && !immediate && tracked) {
              setTimeout(done, 1500);
            } else {
              done();
            }
          }, done);
        } else {
          done();
        }
        return p;
      } catch (e) {
        done();
        throw e;
      }
    };
  }
  var XHR = window.XMLHttpRequest;
  if (XHR && XHR.prototype && XHR.prototype.open && XHR.prototype.send) {
    var origOpen = XHR.prototype.open;
    var origSend = XHR.prototype.send;
    XHR.prototype.open = function (method) {
      try { this.__moonMethod = String(method || 'GET').toUpperCase(); } catch (_) {}
      return origOpen.apply(this, arguments);
    };
    XHR.prototype.send = function (body) {
      var m = this.__moonMethod || 'GET';
      var immediate = (m === 'PUT' || m === 'POST' || m === 'PATCH') && isUploadBody(body);
      var tracked = false;
      var slowTimer = 0;
      if (immediate) {
        tracked = true;
        begin();
      } else {
        slowTimer = setTimeout(function () {
          slowTimer = 0;
          tracked = true;
          begin();
        }, 1500);
      }
      var done = function () {
        if (slowTimer) { clearTimeout(slowTimer); slowTimer = 0; }
        if (tracked) { tracked = false; end(); }
      };
      try { this.addEventListener('loadend', done, { once: true }); } catch (_) { done(); }
      try {
        return origSend.apply(this, arguments);
      } catch (e) {
        done();
        throw e;
      }
    };
  }
})();
"#;

pub const MIDDLE_CLICK_SCRIPT: &str = r#"(function () {
  if (window.__moonMiddleInit) return;
  Object.defineProperty(window, '__moonMiddleInit', { value: true });
  // The host listens to the page and its direct frames. Deeper frames keep the engine's own
  // new-window handling, so their links still open.
  if (window !== window.top && window.parent !== window.top) return;
  const linkOf = (e) => {
    // composedPath() also sees links inside open shadow roots (web components).
    const path = e.composedPath ? e.composedPath() : [e.target];
    for (const n of path) {
      if (!n || n.nodeType !== 1 || !n.matches || !n.matches('a[href], area[href]')) continue;
      const h = n.href || '';
      return typeof h === 'string' && /^https?:/i.test(h) ? h : null;
    }
    return null;
  };
  // Bridge token: replaced natively per WebView. It lives only in this closure (never on
  // window/DOM), and the bridge functions and JSON.stringify are captured at document-start,
  // before any page script can wrap or replace them to read the token.
  const TOKEN = '__MOON_MIDDLE_TOKEN__';
  const jsonStringify = JSON.stringify;
  const reflectApply = Reflect.apply;
  const wvBridge = window.chrome && window.chrome.webview;
  const postWv = wvBridge && typeof wvBridge.postMessage === 'function' ? wvBridge.postMessage : null;
  const wkBridge = window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.moon;
  const postWk = wkBridge && typeof wkBridge.postMessage === 'function' ? wkBridge.postMessage : null;
  // Sends a pre-built JSON string through the captured bridge function via captured Reflect.apply,
  // so page-replaced Function.prototype.call / apply can never observe the payload.
  const post = (s) => {
    try {
      if (postWv) reflectApply(postWv, wvBridge, [s]);
      else if (postWk) reflectApply(postWk, wkBridge, [s]);
    } catch (e) {}
  };
  // Pages such as video grids can swap the element under the pointer between press and
  // release (hover previews); no auxclick reaches the link then, so remember what was pressed.
  let pressed = null;
  // Prototype-free serialization: the token (hex) is concatenated directly and jsonStringify only
  // ever sees the string URL, so an Object.prototype.toJSON hijack can never read the token.
  const open = (h) => {
    pressed = null;
    post('{"type":"moon_middle_link","token":"' + TOKEN + '","url":' + reflectApply(jsonStringify, null, [h]) + '}');
  };
  window.addEventListener('mousedown', (e) => {
    pressed = null;
    if (e.button !== 1 || !e.isTrusted) return;
    const h = linkOf(e);
    if (!h) return;
    e.preventDefault();
    pressed = { h, x: e.clientX, y: e.clientY };
  }, true);
  window.addEventListener('mouseup', (e) => {
    const p = pressed;
    if (e.button !== 1 || !p) return;
    if (Math.abs(e.clientX - p.x) > 8 || Math.abs(e.clientY - p.y) > 8) { pressed = null; return; }
    setTimeout(() => { if (pressed === p) open(p.h); }, 0);
  }, true);
  window.addEventListener('auxclick', (e) => {
    if (e.button !== 1 || !e.isTrusted) return;
    const h = linkOf(e);
    if (!h) return;
    e.preventDefault();
    e.stopPropagation();
    open(h);
  }, true);
  const dismiss = () => post('{"type":"moon_menu_dismiss"}');
  window.addEventListener('pointerdown', dismiss, true);
  // Scrolling fires many wheel events; a few per second are enough to close a menu.
  let lastWheel = -1000;
  window.addEventListener('wheel', (e) => {
    if (e.timeStamp - lastWheel < 200) return;
    lastWheel = e.timeStamp;
    dismiss();
  }, { capture: true, passive: true });
})();"#;


// ---------------------------------------------------------------------------
// Docked Right-Side MoonBrowser DevTools — Native WebView2 CDP Bridge
// Zero overhead when closed: no CDP domains enabled, no event receivers bound.
// ---------------------------------------------------------------------------

pub const DEVTOOLS_MIN_WIDTH: u32 = 280;
pub const DEVTOOLS_MAX_WIDTH: u32 = 900;
pub const DEVTOOLS_DEFAULT_WIDTH: u32 = 420;

const DEVTOOLS_CDP_EVENTS: &[&str] = &[
    "Runtime.consoleAPICalled",
    "Runtime.exceptionThrown",
    "Log.entryAdded",
    "Network.requestWillBeSent",
    "Network.responseReceived",
    "Network.loadingFinished",
    "Network.loadingFailed",
    "Overlay.inspectNodeRequested",
    "DOM.documentUpdated",
];

const DEVTOOLS_ENABLE_DOMAINS: &[&str] = &[
    "Runtime.enable",
    "DOM.enable",
    "CSS.enable",
    "Overlay.enable",
    "Network.enable",
    "Log.enable",
];

const DEVTOOLS_DISABLE_DOMAINS: &[&str] = &[
    "Overlay.hideHighlight",
    "Overlay.disable",
    "CSS.disable",
    "DOM.disable",
    "Network.disable",
    "Log.disable",
    "Runtime.disable",
];

pub fn clamp_devtools_width(width_px: u32) -> u32 {
    width_px.clamp(DEVTOOLS_MIN_WIDTH, DEVTOOLS_MAX_WIDTH)
}

pub fn normalize_devtools_panel(panel_tab: &str) -> &'static str {
    match panel_tab {
        "elements" => "elements",
        "console" => "console",
        "network" => "network",
        "storage" => "storage",
        _ => "elements",
    }
}

pub fn is_allowed_devtools_method(method: &str) -> bool {
    matches!(
        method,
        "Runtime.evaluate"
            | "Runtime.getProperties"
            | "Runtime.releaseObject"
            | "Runtime.callFunctionOn"
            | "DOM.getDocument"
            | "DOM.requestChildNodes"
            | "DOM.getNodeForLocation"
            | "DOM.getOuterHTML"
            | "DOM.setAttributeValue"
            | "DOM.removeAttribute"
            | "DOM.removeNode"
            | "DOM.performSearch"
            | "DOM.getSearchResults"
            | "DOM.discardSearchResults"
            | "DOM.querySelector"
            | "DOM.querySelectorAll"
            | "DOM.describeNode"
            | "DOM.resolveNode"
            | "DOM.pushNodesByBackendIdsToFrontend"
            | "DOM.getBoxModel"
            | "DOM.scrollIntoViewIfNeeded"
            | "CSS.getMatchedStylesForNode"
            | "CSS.getComputedStyleForNode"
            | "CSS.getInlineStylesForNode"
            | "CSS.setStyleTexts"
            | "Overlay.setInspectMode"
            | "Overlay.highlightNode"
            | "Overlay.hideHighlight"
            | "Network.getCookies"
            | "Network.getResponseBody"
            | "Network.deleteCookies"
            | "Network.clearBrowserCookies"
            | "DOMStorage.getDOMStorageItems"
            | "DOMStorage.removeDOMStorageItem"
            | "DOMStorage.clear"
            | "DOMStorage.setDOMStorageItem"
            | "Page.reload"
    )
}

fn cdp_fire_and_forget(webview: &ICoreWebView2, method: &str, params: &str) {
    let hmethod = HSTRING::from(method);
    let hparams = HSTRING::from(params);
    let noop = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
    unsafe {
        let _ = webview.CallDevToolsProtocolMethod(&hmethod, &hparams, &noop);
    }
}

fn detach_devtools_on_main_thread(host: &mut WebViewHost, disable_domains: bool) {
    for (receiver, token) in host.devtools.event_tokens.drain(..) {
        unsafe {
            let _ = receiver.remove_DevToolsProtocolEventReceived(token);
        }
    }
    if let Some(prev_id) = host.devtools.attached_tab_id.take() {
        if disable_domains {
            if let Some(tc) = host.tabs.get(&prev_id) {
                for m in DEVTOOLS_DISABLE_DOMAINS {
                    cdp_fire_and_forget(&tc.webview, m, "{}");
                }
            }
        }
    }
}

fn attach_devtools_to_tab_on_main_thread(app: &AppHandle, host: &mut WebViewHost, tab_id: &str) {
    if host.devtools.attached_tab_id.as_deref() == Some(tab_id) {
        return;
    }
    detach_devtools_on_main_thread(host, true);
    let Some(tc) = host.tabs.get(tab_id) else {
        return;
    };
    let webview = tc.webview.clone();
    let mut tokens: Vec<(ICoreWebView2DevToolsProtocolEventReceiver, i64)> = Vec::with_capacity(DEVTOOLS_CDP_EVENTS.len());
    for &ev_name in DEVTOOLS_CDP_EVENTS {
        let hev = HSTRING::from(ev_name);
        let receiver_res = unsafe { webview.GetDevToolsProtocolEventReceiver(&hev) };
        if let Ok(receiver) = receiver_res {
            let app_ev = app.clone();
            let tid_ev = tab_id.to_string();
            let method_ev = ev_name.to_string();
            let handler = DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_wv, args| {
                let Some(args) = args else { return Ok(()); };
                let mut pwstr = windows_core::PWSTR::null();
                if unsafe { args.ParameterObjectAsJson(&mut pwstr) }.is_ok() {
                    let raw = take_pwstr(pwstr);
                    let params: serde_json::Value =
                        serde_json::from_str(&raw).unwrap_or_else(|_| serde_json::json!({}));
                    let _ = app_ev.emit(
                        "devtools-cdp-event",
                        serde_json::json!({
                            "tab_id": tid_ev,
                            "method": method_ev,
                            "params": params,
                        }),
                    );
                }
                Ok(())
            }));
            let mut token = 0i64;
            if unsafe { receiver.add_DevToolsProtocolEventReceived(&handler, &mut token) }.is_ok() {
                tokens.push((receiver, token));
            }
        }
    }
    for m in DEVTOOLS_ENABLE_DOMAINS {
        cdp_fire_and_forget(&webview, m, "{}");
    }
    host.devtools.attached_tab_id = Some(tab_id.to_string());
    host.devtools.event_tokens = tokens;
}

fn sync_devtools_attachment_on_main_thread(app: &AppHandle, host: &mut WebViewHost) {
    if !host.devtools.open {
        return;
    }
    let next_id = if host.active_is_ntp {
        None
    } else {
        host.active_tab_id.clone()
    };
    if host.devtools.attached_tab_id == next_id {
        return;
    }
    match next_id {
        Some(ref tid) => {
            attach_devtools_to_tab_on_main_thread(app, host, tid);
            let _ = app.emit(
                "devtools-tab-changed",
                serde_json::json!({ "tab_id": tid }),
            );
        }
        None => {
            detach_devtools_on_main_thread(host, true);
            let _ = app.emit(
                "devtools-tab-changed",
                serde_json::json!({ "tab_id": serde_json::Value::Null }),
            );
        }
    }
}

pub fn devtools_open(
    app: &AppHandle,
    state: Arc<SharedState>,
    tab_id: Option<String>,
    panel_tab: String,
    width_px: Option<u32>,
) {
    let norm_panel = normalize_devtools_panel(&panel_tab).to_string();
    let app_cb = app.clone();
    let fallback_tid = state.active_tab_id.lock().unwrap().clone();
    let _ = app.run_on_main_thread(move || {
        HOST.with(|h| {
            let mut host = h.borrow_mut();
            let target_w = match width_px {
                Some(w) if w > 0 => clamp_devtools_width(w),
                _ if host.devtools.width_px >= DEVTOOLS_MIN_WIDTH => host.devtools.width_px,
                _ => DEVTOOLS_DEFAULT_WIDTH,
            };
            host.devtools.open = true;
            host.devtools.panel_tab = norm_panel.clone();
            host.devtools.width_px = target_w;
            let resolved_tid = tab_id
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    if host.active_is_ntp {
                        None
                    } else {
                        host.active_tab_id.clone()
                    }
                })
                .or(fallback_tid);
            if let Some(ref tid) = resolved_tid {
                if !host.active_is_ntp {
                    attach_devtools_to_tab_on_main_thread(&app_cb, &mut host, tid);
                }
            }
            apply_bounds_to_active(&host);
            let _ = app_cb.emit(
                "devtools-state",
                serde_json::json!({
                    "open": true,
                    "tab_id": host.devtools.attached_tab_id,
                    "panel_tab": norm_panel,
                    "width_px": target_w,
                }),
            );
        });
    });
}

pub fn devtools_close(app: &AppHandle) {
    let app_cb = app.clone();
    let _ = app.run_on_main_thread(move || {
        HOST.with(|h| {
            let mut host = h.borrow_mut();
            detach_devtools_on_main_thread(&mut host, true);
            host.devtools.open = false;
            host.devtools.width_px = 0;
            apply_bounds_to_active(&host);
            let _ = app_cb.emit(
                "devtools-state",
                serde_json::json!({
                    "open": false,
                    "tab_id": serde_json::Value::Null,
                    "panel_tab": host.devtools.panel_tab,
                    "width_px": 0,
                }),
            );
        });
    });
}

pub fn devtools_resize(app: &AppHandle, width_px: u32) {
    let clamped = clamp_devtools_width(width_px);
    let _ = app.run_on_main_thread(move || {
        HOST.with(|h| {
            let mut host = h.borrow_mut();
            if host.devtools.open {
                host.devtools.width_px = clamped;
                apply_bounds_to_active(&host);
            }
        });
    });
}

pub async fn devtools_cdp_call(
    app: &AppHandle,
    method: String,
    params_json: String,
) -> Result<String, String> {
    if !is_allowed_devtools_method(&method) {
        return Err(format!("Unsupported DevTools method: {}", method));
    }
    let params_str = if params_json.trim().is_empty() {
        "{}".to_string()
    } else {
        // Validate JSON before forwarding to WebView2
        serde_json::from_str::<serde_json::Value>(&params_json)
            .map_err(|e| format!("Invalid CDP params JSON: {}", e))?;
        params_json
    };

    let (tx, rx) = tokio::sync::oneshot::channel::<Result<String, String>>();
    let scheduled = app.run_on_main_thread(move || {
        HOST.with(|h| {
            let host = h.borrow();
            let target_id = host
                .devtools
                .attached_tab_id
                .clone()
                .or_else(|| {
                    if host.active_is_ntp {
                        None
                    } else {
                        host.active_tab_id.clone()
                    }
                });
            let Some(tid) = target_id else {
                let _ = tx.send(Err("No active web page tab".to_string()));
                return;
            };
            let Some(tc) = host.tabs.get(&tid) else {
                let _ = tx.send(Err("Active tab WebView is not ready".to_string()));
                return;
            };
            let tx_cell = std::rc::Rc::new(RefCell::new(Some(tx)));
            let tx_cb = tx_cell.clone();
            let handler =
                CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |err, json| {
                    if let Some(tx) = tx_cb.borrow_mut().take() {
                        if let Err(e) = err {
                            let _ = tx.send(Err(format!("CDP call failed: {}", e)));
                        } else {
                            let _ = tx.send(Ok(json));
                        }
                    }
                    Ok(())
                }));
            let hmethod = HSTRING::from(method);
            let hparams = HSTRING::from(params_str);
            unsafe {
                if let Err(e) = tc
                    .webview
                    .CallDevToolsProtocolMethod(&hmethod, &hparams, &handler)
                {
                    if let Some(tx) = tx_cell.borrow_mut().take() {
                        let _ = tx.send(Err(format!("CDP dispatch error: {}", e)));
                    }
                }
            }
        });
    });
    if scheduled.is_err() {
        return Err("Failed to schedule DevTools CDP call".to_string());
    }
    rx.await
        .map_err(|_| "DevTools CDP call cancelled".to_string())?
}

#[cfg(test)]
mod devtools_tests {
    use super::*;

    #[test]
    fn devtools_width_clamping() {
        assert_eq!(clamp_devtools_width(0), DEVTOOLS_MIN_WIDTH);
        assert_eq!(clamp_devtools_width(120), DEVTOOLS_MIN_WIDTH);
        assert_eq!(clamp_devtools_width(420), 420);
        assert_eq!(clamp_devtools_width(1500), DEVTOOLS_MAX_WIDTH);
    }

    #[test]
    fn devtools_method_allowlist() {
        assert!(is_allowed_devtools_method("Runtime.evaluate"));
        assert!(is_allowed_devtools_method("DOM.getDocument"));
        assert!(is_allowed_devtools_method("CSS.getComputedStyleForNode"));
        assert!(is_allowed_devtools_method("Overlay.setInspectMode"));
        assert!(is_allowed_devtools_method("Network.getCookies"));
        assert!(is_allowed_devtools_method("Network.getResponseBody"));
        assert!(!is_allowed_devtools_method("Browser.close"));
        assert!(!is_allowed_devtools_method("SystemInfo.getProcessInfo"));
        assert!(!is_allowed_devtools_method(""));
    }

    #[test]
    fn devtools_panel_normalization() {
        assert_eq!(normalize_devtools_panel("elements"), "elements");
        assert_eq!(normalize_devtools_panel("console"), "console");
        assert_eq!(normalize_devtools_panel("network"), "network");
        assert_eq!(normalize_devtools_panel("storage"), "storage");
        assert_eq!(normalize_devtools_panel("unknown"), "elements");
    }
}

#[cfg(test)]
mod middle_link_bridge_tests {
    use super::*;

    const EXPECTED: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    #[test]
    fn missing_or_wrong_token_is_rejected() {
        assert!(!middle_link_allowed(None, EXPECTED, "https://example.com/", true));
        assert!(!middle_link_allowed(Some(""), EXPECTED, "https://example.com/", true));
        assert!(!middle_link_allowed(Some("wrong"), EXPECTED, "https://example.com/", true));
        assert!(!middle_link_allowed(Some(&EXPECTED[..63]), EXPECTED, "https://example.com/", true));
        let mut near = EXPECTED.to_string();
        near.replace_range(63..64, "0");
        assert!(!middle_link_allowed(Some(&near), EXPECTED, "https://example.com/", true));
        assert!(!middle_link_allowed(Some(""), "", "https://example.com/", true));
    }

    #[test]
    fn valid_token_with_gesture_is_accepted() {
        assert!(middle_link_allowed(Some(EXPECTED), EXPECTED, "https://example.com/", true));
        assert!(middle_link_allowed(Some(EXPECTED), EXPECTED, "http://example.com/a?b=c", true));
    }

    #[test]
    fn valid_token_without_native_gesture_is_rejected() {
        assert!(!middle_link_allowed(Some(EXPECTED), EXPECTED, "https://example.com/", false));
    }

    #[test]
    fn non_http_urls_are_rejected() {
        for u in ["javascript:alert(1)", "file:///C:/x", "data:text/html,hi", "moon://settings", "", "ftp://example.com/"] {
            assert!(!middle_link_allowed(Some(EXPECTED), EXPECTED, u, true), "{u}");
            assert!(!middle_link_url_ok(u), "{u}");
        }
        assert!(!middle_link_url_ok(&format!("https://example.com/{}", "a".repeat(8200))));
    }

    #[test]
    fn per_webview_token_is_random_and_injected_into_closure_only() {
        let tok = new_middle_click_token();
        assert_eq!(tok.len(), 64);
        assert!(tok.bytes().all(|b| b.is_ascii_hexdigit()));
        let script = middle_click_script(&tok);
        assert!(!script.contains("__MOON_MIDDLE_TOKEN__"));
        assert!(script.contains(&format!("const TOKEN = '{tok}';")));
        assert!(!script.contains("token: TOKEN"));
        assert!(script.trim_start().starts_with("(function () {"));
        assert!(middle_link_request_valid(Some(&tok), &tok, "https://example.com/"));
        assert!(!middle_link_request_valid(None, &tok, "https://example.com/"));
    }

    #[test]
    fn tokens_are_distinct_per_webview_and_not_accepted_across_tabs() {
        let tab_a = new_middle_click_token();
        let tab_b = new_middle_click_token();
        assert_ne!(tab_a, tab_b);
        assert!(middle_click_script(&tab_a).contains(&tab_a));
        assert!(!middle_click_script(&tab_b).contains(&tab_a));
        // Tab A's token works in tab A but is rejected by tab B's handler, and vice versa.
        assert!(middle_link_request_valid(Some(&tab_a), &tab_a, "https://example.com/"));
        assert!(!middle_link_request_valid(Some(&tab_a), &tab_b, "https://example.com/"));
        assert!(!middle_link_request_valid(Some(&tab_b), &tab_a, "https://example.com/"));
        // A tab whose token is missing (never registered) accepts nothing.
        assert!(!middle_link_request_valid(Some(""), "", "https://example.com/"));
    }

    #[test]
    fn injected_script_captures_json_stringify_before_page_scripts() {
        let script = middle_click_script(&new_middle_click_token());
        let capture = script.find(concat!("const jsonStringify = JSON", ".stringify;")).expect("captures JSON.stringify");
        let token = script.find("const TOKEN = '").expect("token");
        let send = script.find("reflectApply(jsonStringify, null, [h])").expect("open uses captured stringify on the URL string");
        assert!(capture < send);
        assert!(token < script.len());
        // No bare JSON stringify call remains anywhere in the script.
        assert_eq!(script.matches(concat!("JSON", ".stringify(")).count(), 0);
        assert!(!script.contains("= JSON.stringify(obj)"));
    }

    #[test]
    fn injected_script_is_prototype_free_and_uses_reflect_apply() {
        let script = middle_click_script(&new_middle_click_token());
        assert!(script.contains("const reflectApply = Reflect.apply;"));
        assert!(!script.contains(".call("));
        assert!(!script.contains(".apply("));
        // The token is never placed in an object literal that gets serialized.
        assert!(!script.contains("token: TOKEN"));
        assert!(!script.contains("jsonStringify(obj)"));
        assert!(script.contains("'{\"type\":\"moon_middle_link\",\"token\":\"' + TOKEN + '\",\"url\":' + reflectApply(jsonStringify, null, [h]) + '}'"));
        // Every bridge send goes through captured Reflect.apply.
        assert_eq!(script.matches("reflectApply(postWv, wvBridge, [s])").count(), 1);
        assert_eq!(script.matches("reflectApply(postWk, wkBridge, [s])").count(), 1);
    }

    #[test]
    fn one_native_gesture_authorizes_at_most_one_middle_link() {
        // No gesture yet.
        assert_eq!(claim_gesture_seq(0, 0, true), None);
        // One press: first message claims it, the second for the same gesture is rejected.
        let consumed = claim_gesture_seq(1, 0, true).expect("first claim");
        assert_eq!(consumed, 1);
        assert_eq!(claim_gesture_seq(1, consumed, true), None);
        // A new press authorizes exactly one more.
        let consumed = claim_gesture_seq(2, consumed, true).expect("new gesture");
        assert_eq!(consumed, 2);
        assert_eq!(claim_gesture_seq(2, consumed, true), None);
        // Stale gestures outside the time window are not claimable.
        assert_eq!(claim_gesture_seq(3, consumed, false), None);
        // Two presses before any message: two claims, then rejected.
        let c1 = claim_gesture_seq(5, consumed, true).expect("queued gesture");
        let c2 = claim_gesture_seq(5, c1, true).expect("second queued gesture");
        assert_eq!((c1, c2), (3, 4));
        let c3 = claim_gesture_seq(5, c2, true).expect("third queued gesture");
        assert_eq!(c3, 5);
        assert_eq!(claim_gesture_seq(5, c3, true), None);
    }
}
