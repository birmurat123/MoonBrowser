use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

pub enum SingleInstanceOutcome {
    Primary,
    ForwardedToPrimary,
}

fn instance_hash_suffix() -> Option<String> {
    let custom_dir = std::env::var("MOON_USER_DATA_DIR").ok()?;
    let trimmed = custom_dir.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut hasher = DefaultHasher::new();
    trimmed.to_ascii_lowercase().hash(&mut hasher);
    Some(format!("{:016x}", hasher.finish()))
}

fn strip_windows_verbatim_prefix(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{}", rest))
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path.to_path_buf()
    }
}

/// Parse command-line arguments into navigable URLs:
/// - Skips `argv[0]` (executable path) and flags (`-*`)
/// - Accepts `http://`, `https://`, and `file://` URLs
/// - Accepts local `.html` / `.htm` file paths and converts them to canonical `file:///` URLs
pub fn parse_cli_urls(args: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for raw in args.iter().skip(1) {
        let trimmed = raw.trim().trim_matches('"').trim();
        if trimmed.is_empty() || trimmed.starts_with('-') {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("http://") || lower.starts_with("https://") {
            if let Ok(parsed) = url::Url::parse(trimmed) {
                if parsed.host_str().is_some() {
                    out.push(parsed.to_string());
                }
            }
            continue;
        }
        if lower.starts_with("file://") {
            if let Ok(parsed) = url::Url::parse(trimmed) {
                out.push(parsed.to_string());
            }
            continue;
        }
        if lower.ends_with(".html") || lower.ends_with(".htm") {
            let candidate = PathBuf::from(trimmed);
            let abs = if candidate.is_absolute() {
                candidate
            } else if let Ok(cwd) = std::env::current_dir() {
                cwd.join(candidate)
            } else {
                candidate
            };
            let normalized = std::fs::canonicalize(&abs)
                .map(|p| strip_windows_verbatim_prefix(&p))
                .unwrap_or(abs);
            if let Ok(file_url) = url::Url::from_file_path(&normalized) {
                out.push(file_url.to_string());
            }
        }
    }
    out
}

#[cfg(target_os = "windows")]
mod platform {
    use super::{instance_hash_suffix, SingleInstanceOutcome};
    use crate::SharedState;
    use std::sync::{Arc, Mutex, OnceLock};
    use tauri::{AppHandle, Manager};
    use windows::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HWND, LPARAM, LRESULT, WPARAM,
    };
    use windows::Win32::System::DataExchange::COPYDATASTRUCT;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::WindowsAndMessaging::{
        AllowSetForegroundWindow, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
        FindWindowW, GetMessageW, GetWindowThreadProcessId, IsIconic, PostMessageW, RegisterClassW,
        SendMessageTimeoutW, SetForegroundWindow, ShowWindow, TranslateMessage, HWND_MESSAGE, MSG,
        SMTO_ABORTIFHUNG, SW_RESTORE, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLOSE, WM_COPYDATA,
        WNDCLASSW,
    };
    use windows_core::{HSTRING, PCWSTR};

    const COPYDATA_MAGIC: usize = 0x4D4F_4F4E; // "MOON"

    struct ListenerCtx {
        app: AppHandle,
        state: Arc<SharedState>,
    }

    static LISTENER_CTX: OnceLock<Mutex<Option<ListenerCtx>>> = OnceLock::new();
    static PRIMARY_MUTEX_HANDLE: Mutex<Option<isize>> = Mutex::new(None);
    static LISTENER_HWND: Mutex<Option<isize>> = Mutex::new(None);

    fn instance_names() -> (String, String) {
        if let Some(h) = instance_hash_suffix() {
            return (
                format!("Local\\MoonBrowser_SingleInstance_{}", h),
                format!("MoonBrowserSingleInstanceMsg_{}", h),
            );
        }
        (
            "Local\\MoonBrowser_SingleInstance_v1".to_string(),
            "MoonBrowserSingleInstanceMsg".to_string(),
        )
    }

    pub fn try_acquire_or_forward(argv: &[String]) -> SingleInstanceOutcome {
        let (mutex_name, class_name) = instance_names();
        let hmutex_name = HSTRING::from(mutex_name.as_str());
        unsafe {
            let Ok(handle) = CreateMutexW(None, false, &hmutex_name) else {
                return SingleInstanceOutcome::Primary;
            };
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = CloseHandle(handle);
                let _ = forward_argv_to_primary(&class_name, argv);
                return SingleInstanceOutcome::ForwardedToPrimary;
            }
            *PRIMARY_MUTEX_HANDLE.lock().unwrap() = Some(handle.0 as isize);
        }
        SingleInstanceOutcome::Primary
    }

    fn forward_argv_to_primary(class_name: &str, argv: &[String]) -> bool {
        let payload = serde_json::to_vec(argv).unwrap_or_else(|_| b"[]".to_vec());
        let hclass = HSTRING::from(class_name);
        for _ in 0..60 {
            unsafe {
                if let Ok(hwnd) = FindWindowW(&hclass, PCWSTR::null()) {
                    if !hwnd.0.is_null() {
                        let mut pid = 0u32;
                        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
                        if pid != 0 {
                            let _ = AllowSetForegroundWindow(pid);
                        }
                        let cds = COPYDATASTRUCT {
                            dwData: COPYDATA_MAGIC,
                            cbData: payload.len() as u32,
                            lpData: payload.as_ptr() as *mut core::ffi::c_void,
                        };
                        let mut result = 0usize;
                        let ok = SendMessageTimeoutW(
                            hwnd,
                            WM_COPYDATA,
                            WPARAM(0),
                            LPARAM(&cds as *const COPYDATASTRUCT as isize),
                            SMTO_ABORTIFHUNG,
                            5000,
                            Some(&mut result),
                        );
                        if ok.0 != 0 {
                            return true;
                        }
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        false
    }

    pub fn release_primary_lock() {
        if let Some(raw_hwnd) = LISTENER_HWND.lock().unwrap().take() {
            unsafe {
                let hwnd = HWND(raw_hwnd as *mut core::ffi::c_void);
                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        if let Some(raw_h) = PRIMARY_MUTEX_HANDLE.lock().unwrap().take() {
            unsafe {
                let _ = CloseHandle(HANDLE(raw_h as *mut core::ffi::c_void));
            }
        }
    }

    unsafe extern "system" fn listener_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_COPYDATA {
            let cds_ptr = lparam.0 as *const COPYDATASTRUCT;
            if !cds_ptr.is_null() {
                let cds = &*cds_ptr;
                if cds.dwData == COPYDATA_MAGIC && !cds.lpData.is_null() && cds.cbData > 0 {
                    let bytes =
                        std::slice::from_raw_parts(cds.lpData as *const u8, cds.cbData as usize);
                    if let Ok(argv) = serde_json::from_slice::<Vec<String>>(bytes) {
                        if let Some(lock) = LISTENER_CTX.get() {
                            let ctx_clone = lock
                                .lock()
                                .unwrap()
                                .as_ref()
                                .map(|c| (c.app.clone(), c.state.clone()));
                            if let Some((app, state)) = ctx_clone {
                                crate::handle_second_instance_argv(&app, &state, argv);
                            }
                        }
                    }
                    return LRESULT(1);
                }
            }
        } else if msg == WM_CLOSE {
            let _ = DestroyWindow(hwnd);
            return LRESULT(0);
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    pub fn start_listener(app: AppHandle, state: Arc<SharedState>) {
        let (_, class_name) = instance_names();
        let cell = LISTENER_CTX.get_or_init(|| Mutex::new(None));
        *cell.lock().unwrap() = Some(ListenerCtx { app, state });

        std::thread::spawn(move || unsafe {
            let Ok(hinstance) = GetModuleHandleW(None) else {
                return;
            };
            let hclass = HSTRING::from(class_name.as_str());
            let wc = WNDCLASSW {
                lpfnWndProc: Some(listener_wnd_proc),
                hInstance: hinstance.into(),
                lpszClassName: PCWSTR::from_raw(hclass.as_ptr()),
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);
            let Ok(hwnd) = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                &hclass,
                PCWSTR::null(),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                Some(hinstance.into()),
                None,
            ) else {
                return;
            };
            if hwnd.0.is_null() {
                return;
            }
            *LISTENER_HWND.lock().unwrap() = Some(hwnd.0 as isize);

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        });
    }

    pub fn restore_and_focus_main_window(app: &AppHandle) {
        let app_focus = app.clone();
        let _ = app.run_on_main_thread(move || {
            if let Some(win) = app_focus.get_webview_window("main") {
                let _ = win.unminimize();
                let _ = win.show();
                let _ = win.set_focus();
                if let Ok(raw_hwnd) = win.hwnd() {
                    unsafe {
                        let hwnd = HWND(raw_hwnd.0);
                        if IsIconic(hwnd).as_bool() {
                            let _ = ShowWindow(hwnd, SW_RESTORE);
                        }
                        let _ = SetForegroundWindow(hwnd);
                    }
                }
            }
        });
    }
}

#[cfg(unix)]
mod platform {
    use super::{instance_hash_suffix, SingleInstanceOutcome};
    use crate::SharedState;
    use std::io::{Read, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};
    use tauri::{AppHandle, Manager};

    static LISTENER_HOLDER: Mutex<Option<(UnixListener, PathBuf)>> = Mutex::new(None);
    static ACTIVE_SOCK_PATH: Mutex<Option<PathBuf>> = Mutex::new(None);

    fn socket_path() -> PathBuf {
        let base = std::env::var("XDG_RUNTIME_DIR")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let name = match instance_hash_suffix() {
            Some(h) => format!("moonbrowser-si-{}.sock", h),
            None => "moonbrowser-si-v1.sock".to_string(),
        };
        base.join(name)
    }

    pub fn try_acquire_or_forward(argv: &[String]) -> SingleInstanceOutcome {
        let path = socket_path();
        if let Ok(mut stream) = UnixStream::connect(&path) {
            let payload = serde_json::to_vec(argv).unwrap_or_else(|_| b"[]".to_vec());
            let _ = stream.write_all(&payload);
            let _ = stream.shutdown(std::net::Shutdown::Write);
            return SingleInstanceOutcome::ForwardedToPrimary;
        }
        // Stale socket file from a previous crash -> clean up and bind
        let _ = std::fs::remove_file(&path);
        match UnixListener::bind(&path) {
            Ok(listener) => {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
                }
                *ACTIVE_SOCK_PATH.lock().unwrap() = Some(path.clone());
                *LISTENER_HOLDER.lock().unwrap() = Some((listener, path));
                SingleInstanceOutcome::Primary
            }
            Err(_) => {
                // Race with another instance starting at the exact same moment
                std::thread::sleep(std::time::Duration::from_millis(80));
                if let Ok(mut stream) = UnixStream::connect(&path) {
                    let payload = serde_json::to_vec(argv).unwrap_or_else(|_| b"[]".to_vec());
                    let _ = stream.write_all(&payload);
                    let _ = stream.shutdown(std::net::Shutdown::Write);
                    return SingleInstanceOutcome::ForwardedToPrimary;
                }
                SingleInstanceOutcome::Primary
            }
        }
    }

    pub fn start_listener(app: AppHandle, state: Arc<SharedState>) {
        let Some((listener, _path)) = LISTENER_HOLDER.lock().unwrap().take() else {
            return;
        };
        std::thread::spawn(move || {
            for conn in listener.incoming() {
                if let Ok(mut stream) = conn {
                    let mut buf = Vec::new();
                    if stream.read_to_end(&mut buf).is_ok() {
                        if let Ok(argv) = serde_json::from_slice::<Vec<String>>(&buf) {
                            crate::handle_second_instance_argv(&app, &state, argv);
                        }
                    }
                }
            }
        });
    }

    pub fn release_primary_lock() {
        let _ = LISTENER_HOLDER.lock().unwrap().take();
        if let Some(p) = ACTIVE_SOCK_PATH.lock().unwrap().take() {
            let _ = std::fs::remove_file(p);
        }
    }

    pub fn restore_and_focus_main_window(app: &AppHandle) {
        let app_focus = app.clone();
        let _ = app.run_on_main_thread(move || {
            if let Some(win) = app_focus.get_webview_window("main") {
                let _ = win.unminimize();
                let _ = win.show();
                let _ = win.set_focus();
            }
        });
    }
}

pub use platform::{
    release_primary_lock, restore_and_focus_main_window, start_listener, try_acquire_or_forward,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_http_https_file_and_local_html_paths() {
        // A bare local path is only absolute on its own platform.
        #[cfg(windows)]
        let (local_path, local_url) = (
            r"C:\Users\Public\demo.htm",
            "file:///C:/Users/Public/demo.htm",
        );
        #[cfg(not(windows))]
        let (local_path, local_url) = (
            "/nonexistent/Public/demo.htm",
            "file:///nonexistent/Public/demo.htm",
        );
        let args = vec![
            r"C:\Program Files\MoonBrowser\moonbrowser.exe".to_string(),
            "--some-flag".to_string(),
            "https://example.com".to_string(),
            "http://example.org/path?a=1".to_string(),
            "file:///C:/Users/Public/guide.html".to_string(),
            local_path.to_string(),
            "javascript:alert(1)".to_string(),
            "--ghost".to_string(),
        ];
        let parsed = parse_cli_urls(&args);
        assert_eq!(parsed.len(), 4);
        assert_eq!(parsed[0], "https://example.com/");
        assert_eq!(parsed[1], "http://example.org/path?a=1");
        assert_eq!(parsed[2], "file:///C:/Users/Public/guide.html");
        assert_eq!(parsed[3], local_url);
    }

    #[test]
    fn skips_flags_and_exe_only() {
        let args = vec![
            "moonbrowser.exe".to_string(),
            "--ghost".to_string(),
            "-v".to_string(),
        ];
        assert!(parse_cli_urls(&args).is_empty());
    }
}
