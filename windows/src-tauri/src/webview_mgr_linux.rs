use serde::Serialize;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::collections::HashMap;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};

use gtk::prelude::*;
use webkit2gtk::{
    ContextMenuExt, HitTestResultExt,
    CookieAcceptPolicy, CookieManagerExt, Download, DownloadExt,
    InstallMissingMediaPluginsPermissionRequest, LoadEvent,
    NavigationPolicyDecision, NavigationPolicyDecisionExt, NetworkProxyMode, NetworkProxySettings, PermissionRequestExt,
    PolicyDecisionExt, PolicyDecisionType, PrintOperation, PrintOperationExt, SettingsExt,
    URIRequestExt, UserContentInjectedFrames, UserContentManager, UserContentManagerExt,
    UserMediaPermissionRequest, UserScript, UserScriptInjectionTime, UserStyleSheet, WebContext,
    WebContextExt, WebResourceExt, WebView, WebViewExt, WebsiteDataManager, WebsiteDataManagerExt,
};

use crate::linux_adblock::{
    attach_filters_to_ucm, build_generic_cosmetic_stylesheet, init_starter_filter_on_main_thread,
    sync_full_filters, ContentFilterHandle, FilterStoreHandle,
};
use crate::privacy::{classify_blocked_request, sanitize_navigation_url, BlockCategory};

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
use crate::scripts::{
    build_autofill_js, build_cosmetic_inject_js, build_custom_cosmetic_inject_js,
    build_document_start_script_with_extras, build_element_picker_js, build_find_in_page_js,
    build_force_dark_js, build_reader_mode_js, ScriptExtras, HOVER_CONVERTER_SCRIPT,
    PASSWORD_MANAGER_SCRIPT, TRIGGER_PIP_JS,
};
use crate::state::{
    data_dir, extract_host, is_blocked_navigation_scheme, unix_now, DownloadItem, LayoutInsets,
};
use crate::SharedState;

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

#[derive(Debug, Clone, Serialize)]
pub struct SavePasswordPromptEvent {
    pub origin: String,
    pub domain: String,
    pub username: String,
    pub password: String,
}

pub fn sanitize_download_filename(raw: &str) -> String {
    crate::audit_hardening::sanitize_download_filename_strict(raw)
}

pub fn is_dangerous_download_filename(filename: &str) -> bool {
    let safe = sanitize_download_filename(filename);
    let lower = safe.trim().to_lowercase();
    const DANGEROUS_EXTS: &[&str] = &[
        ".exe", ".scr", ".bat", ".cmd", ".msi", ".sh", ".run", ".appimage", ".deb", ".rpm",
        ".desktop", ".vbs", ".js", ".jse", ".ps1", ".jar", ".dll", ".so", ".iso", ".img",
    ];
    DANGEROUS_EXTS.iter().any(|ext| lower.ends_with(ext))
}

fn sandboxed_download_path(filename: &str, base_dir: &std::path::Path) -> Option<std::path::PathBuf> {
    let base = base_dir.to_path_buf();
    let _ = std::fs::create_dir_all(&base);
    let safe_name = sanitize_download_filename(filename);
    let mut candidate = base.join(&safe_name);
    if candidate.parent() != Some(base.as_path()) {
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

fn extract_http_origin(raw_url: &str) -> Option<String> {
    let u = url::Url::parse(raw_url).ok()?;
    if u.scheme() != "http" && u.scheme() != "https" {
        return None;
    }
    Some(u.origin().ascii_serialization())
}

pub fn build_desktop_chrome_ua(default_ua: &str, _browser_version: Option<&str>) -> String {
    default_ua.to_string()
}

pub fn sanitize_client_hints_brand(_val: &str) -> Option<String> {
    None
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
    script
}

struct LinuxTab {
    webview: WebView,
    ucm: UserContentManager,
    #[allow(dead_code)]
    incognito: bool,
    filters_attached: bool,
    /// Per-WebView secret echoed by the middle-click script; never shared across tabs.
    middle_token: String,
    /// Native GTK input tracking for this WebView (middle-click bridge + password autofill).
    gestures: Rc<TabGestures>,
}

#[derive(Default)]
struct LinuxHost {
    gtk_window: Option<gtk::ApplicationWindow>,
    overlay: Option<gtk::Overlay>,
    normal_ctx: Option<WebContext>,
    ephemeral_ctx: Option<WebContext>,
    container_ctxs: HashMap<String, WebContext>,
    tabs: HashMap<String, LinuxTab>,
    pending_ghost_navs: HashMap<String, String>,
    pending_initial_loads: Vec<(String, String)>,
    content_filters: Vec<ContentFilterHandle>,
    generic_cosmetic_sheet: Option<UserStyleSheet>,
    filters_fingerprint: Option<String>,
    filters_initialized: bool,
    downloads: HashMap<String, Download>,
    active_tab_id: Option<String>,
    secondary_tab_id: Option<String>,
    active_is_ntp: bool,
    insets: LayoutInsets,
    /// While an HTML menu is open, the page starts below the menu so the menu stays visible.
    menu_hole_bottom: f64,
    devtools_open: bool,
    devtools_width_px: u32,
    html_fullscreen_tab_id: Option<String>,
    browser_fullscreen: bool,
    was_maximized_before_fs: bool,
    fullscreen_applied: bool,
}

impl LinuxHost {
    fn is_fullscreen(&self) -> bool {
        self.browser_fullscreen || self.html_fullscreen_tab_id.is_some()
    }
}

thread_local! {
    static HOST: RefCell<LinuxHost> = RefCell::new(LinuxHost::default());
}

fn compute_viewport(host: &LinuxHost) -> (i32, i32, i32, i32) {
    let (win_w, win_h) = host
        .overlay
        .as_ref()
        .map(|ov| (ov.allocated_width(), ov.allocated_height()))
        .filter(|(w, h)| *w > 1 && *h > 1)
        .or_else(|| {
            host.gtk_window
                .as_ref()
                .map(|w| w.size())
                .filter(|(w, h)| *w > 1 && *h > 1)
        })
        .unwrap_or((1240, 760));
    if host.is_fullscreen() {
        return (0, 0, win_w.max(1), win_h.max(1));
    }
    let left = host.insets.left.round().max(0.0) as i32;
    let mut top = host.insets.top.round().max(0.0) as i32;
    if host.menu_hole_bottom > 0.0 {
        top = top.max(host.menu_hole_bottom.round() as i32);
    }
    let dt_right = if host.devtools_open { host.devtools_width_px as i32 } else { 0 };
    let right = host.insets.right.round().max(0.0) as i32 + dt_right;
    let w = (win_w - left - right).max(1);
    let h = (win_h - top).max(1);
    (left, top, w, h)
}

fn rect_for_overlay_widget(host: &LinuxHost, widget: &gtk::Widget) -> Option<gtk::gdk::Rectangle> {
    let (left, top, w, h) = compute_viewport(host);
    let is_fs = host.is_fullscreen();
    let hide_all = host.active_is_ntp || (!is_fs && host.insets.overlay_open);
    if hide_all {
        return Some(gtk::gdk::Rectangle::new(left, top, 1, 1));
    }
    let split_active = !is_fs
        && host.secondary_tab_id.is_some()
        && host.secondary_tab_id != host.active_tab_id;
    let target_ptr = widget.as_ptr();

    if let Some(active_id) = host.active_tab_id.as_deref() {
        if let Some(tab) = host.tabs.get(active_id) {
            if tab.webview.upcast_ref::<gtk::Widget>().as_ptr() == target_ptr {
                let pw = if split_active { (w / 2).max(1) } else { w };
                return Some(gtk::gdk::Rectangle::new(left, top, pw, h));
            }
        }
    }
    if split_active {
        if let Some(sec_id) = host.secondary_tab_id.as_deref() {
            if let Some(tab) = host.tabs.get(sec_id) {
                if tab.webview.upcast_ref::<gtk::Widget>().as_ptr() == target_ptr {
                    let half = (w / 2).max(1);
                    let sw = (w - half).max(1);
                    return Some(gtk::gdk::Rectangle::new(left + half, top, sw, h));
                }
            }
        }
    }
    Some(gtk::gdk::Rectangle::new(left, top, 1, 1))
}

fn sync_linux_fullscreen_on_main_thread(app: &AppHandle) {
    enum Action {
        None,
        Enter(gtk::ApplicationWindow),
        Exit(gtk::ApplicationWindow, bool),
    }

    let (action, is_fs) = HOST.with(|h| {
        let mut host = h.borrow_mut();
        let fs = host.is_fullscreen();
        let Some(w) = host.gtk_window.clone() else {
            return (Action::None, fs);
        };
        if fs && !host.fullscreen_applied {
            host.was_maximized_before_fs = w.is_maximized();
            host.fullscreen_applied = true;
            (Action::Enter(w), true)
        } else if !fs && host.fullscreen_applied {
            host.fullscreen_applied = false;
            (Action::Exit(w, host.was_maximized_before_fs), false)
        } else {
            (Action::None, fs)
        }
    });

    match action {
        Action::Enter(w) => {
            w.fullscreen();
            let _ = app.emit("fullscreen-changed", true);
        }
        Action::Exit(w, was_max) => {
            w.unfullscreen();
            if was_max {
                w.maximize();
            }
            let _ = app.emit("fullscreen-changed", false);
        }
        Action::None => {
            let _ = app.emit("fullscreen-changed", is_fs);
        }
    }

    apply_bounds_on_main_thread();
}

fn exit_linux_html_fullscreen_js_in_tab(tab_id: &str) {
    let wv_opt = HOST.with(|h| h.borrow().tabs.get(tab_id).map(|t| t.webview.clone()));
    if let Some(wv) = wv_opt {
        wv.run_javascript(
            "try{if(document.fullscreenElement)document.exitFullscreen();}catch(_){}",
            None::<&gtk::gio::Cancellable>,
            |_| {},
        );
    }
}

fn set_linux_html_fullscreen(app: &AppHandle, tab_id: &str, entering: bool) {
    HOST.with(|h| {
        let mut host = h.borrow_mut();
        if entering {
            if host.active_tab_id.as_deref() == Some(tab_id) {
                host.html_fullscreen_tab_id = Some(tab_id.to_string());
            }
        } else if host.html_fullscreen_tab_id.as_deref() == Some(tab_id) {
            host.html_fullscreen_tab_id = None;
        }
    });
    sync_linux_fullscreen_on_main_thread(app);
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
            exit_linux_html_fullscreen_js_in_tab(&tid);
        }
        sync_linux_fullscreen_on_main_thread(&app_cb);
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
            exit_linux_html_fullscreen_js_in_tab(&tid);
        }
        if was_fs {
            sync_linux_fullscreen_on_main_thread(&app_cb);
        }
    });
}

fn ensure_linux_window_visible(app: &AppHandle, tag: &str) {
    let debug = std::env::var("MOON_DEBUG_LINUX").as_deref() == Ok("1");
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
    }
    let snapshot = HOST.with(|h| {
        let Ok(host) = h.try_borrow() else {
            return None;
        };
        Some((
            host.gtk_window.clone(),
            host.overlay.clone(),
            host.tabs.len(),
            host.active_tab_id.clone(),
            host.insets.clone(),
        ))
    });
    if let Some((Some(w), ov, tab_count, active_id, insets)) = snapshot {
        if !w.is_visible() {
            w.show();
        }
        w.present();
        if debug {
            let (gw, gh) = w.size();
            let (ow, oh) = ov
                .as_ref()
                .map(|o| (o.allocated_width(), o.allocated_height()))
                .unwrap_or((0, 0));
            eprintln!(
                "[moon-linux:{}] visible={} mapped={} win={}x{} overlay={}x{} tabs={} active={:?} insets=({},{},{},ov={})",
                tag,
                w.is_visible(),
                w.is_mapped(),
                gw,
                gh,
                ow,
                oh,
                tab_count,
                active_id,
                insets.left,
                insets.top,
                insets.right,
                insets.overlay_open,
            );
        }
    }
    apply_bounds_on_main_thread();
}

fn apply_bounds_on_main_thread() {
    let (actions, overlay) = HOST.with(|h| {
        let Ok(host) = h.try_borrow() else {
            return (Vec::new(), None);
        };
        let is_fs = host.is_fullscreen();
        let hide_all = host.active_is_ntp || (!is_fs && host.insets.overlay_open);
        let split_active = !hide_all
            && !is_fs
            && host.secondary_tab_id.is_some()
            && host.secondary_tab_id != host.active_tab_id;
        let acts: Vec<(WebView, bool)> = host
            .tabs
            .iter()
            .map(|(id, tab)| {
                let show = (!hide_all && host.active_tab_id.as_deref() == Some(id.as_str()))
                    || (split_active && host.secondary_tab_id.as_deref() == Some(id.as_str()));
                (tab.webview.clone(), show)
            })
            .collect();
        (acts, host.overlay.clone())
    });

    for (wv, show) in actions {
        if show {
            wv.show_all();
        } else {
            wv.hide();
        }
    }
    if let Some(ov) = overlay {
        ov.queue_resize();
    }
}

fn configure_context_proxy_and_cookies(ctx: &WebContext, state: &SharedState) {
    // Smaller in-memory resource caches than the default WebBrowser model (lower RAM, same behaviour).
    ctx.set_cache_model(webkit2gtk::CacheModel::DocumentBrowser);
    let block_3p = {
        let s = state.settings.lock().unwrap();
        state.is_ghost_window || s.block_third_party_cookies
    };
    if let Some(cm) = ctx.cookie_manager() {
        cm.set_accept_policy(if block_3p {
            CookieAcceptPolicy::NoThirdParty
        } else {
            CookieAcceptPolicy::Always
        });
    }
    if let Some(dm) = ctx.website_data_manager() {
        if state.is_ghost_window {
            // Fail-closed: route all Ghost traffic through Tor SOCKS5 (or unreachable port 1 if Tor failed)
            let socks_port = state.tor_daemon.as_ref().map(|t| t.socks_port).unwrap_or(1);
            let uri = format!("socks5://127.0.0.1:{}", socks_port);
            let mut proxy = NetworkProxySettings::new(Some(uri.as_str()), &[]);
            dm.set_network_proxy_settings(NetworkProxyMode::Custom, Some(&mut proxy));
        } else {
            let validated = {
                let s = state.settings.lock().unwrap();
                crate::audit_hardening::validate_proxy_config(
                    &s.proxy_mode,
                    &s.proxy_scheme,
                    &s.proxy_host,
                    s.proxy_port,
                    &s.proxy_bypass_list,
                )
                .ok()
                .flatten()
            };
            if let Some(vp) = validated {
                let uri = format!("{}://{}:{}", vp.scheme, vp.host, vp.port);
                let ignore_refs: Vec<&str> = if vp.bypass_list.is_empty() {
                    vec!["127.0.0.1", "localhost"]
                } else {
                    vp.bypass_list.iter().map(|s| s.as_str()).collect()
                };
                let mut proxy = NetworkProxySettings::new(Some(uri.as_str()), &ignore_refs);
                dm.set_network_proxy_settings(NetworkProxyMode::Custom, Some(&mut proxy));
            }
        }
    }
}

fn attach_download_handler(ctx: &WebContext, app: AppHandle, state: Arc<SharedState>) {
    ctx.connect_download_started(move |_ctx, download| {
        let req_url = download
            .request()
            .and_then(|r| r.uri())
            .map(|u| u.to_string())
            .unwrap_or_default();
        if is_blocked_navigation_scheme(&req_url) {
            download.cancel();
            return;
        }
        let app_dl = app.clone();
        let state_dl = state.clone();
        let url_for_dest = req_url.clone();
        download.connect_decide_destination(move |dl, suggested| {
            let safe_name = sanitize_download_filename(suggested);
            if is_dangerous_download_filename(&safe_name) && !state_dl.is_download_approved(&url_for_dest) {
                let host = extract_host(&url_for_dest).unwrap_or_default();
                let tab_id = state_dl
                    .active_tab_id
                    .lock()
                    .unwrap()
                    .clone()
                    .unwrap_or_default();
                state_dl
                    .last_dangerous_download
                    .lock()
                    .unwrap()
                    .replace(safe_name.clone());
                let _ = app_dl.emit(
                    "dangerous-download-warning",
                    DangerousDownloadWarningEvent {
                        tab_id,
                        url: url_for_dest.clone(),
                        filename: safe_name,
                        host,
                    },
                );
                dl.cancel();
                return true;
            }
            let dl_base = crate::state::effective_download_dir(&state_dl.settings.lock().unwrap());
            let Some(dest_path) = sandboxed_download_path(&safe_name, &dl_base) else {
                dl.cancel();
                return true;
            };
            let dest_str = dest_path.to_string_lossy().to_string();
            let dl_id = uuid::Uuid::new_v4().to_string();
            {
                let mut dls = state_dl.downloads.lock().unwrap();
                dls.insert(
                    0,
                    DownloadItem {
                        id: dl_id.clone(),
                        filename: safe_name,
                        url: url_for_dest.clone(),
                        path: dest_str.clone(),
                        bytes_received: 0,
                        total_bytes: 0,
                        state: "in_progress".to_string(),
                        can_resume: false,
                        paused: false,
                        started_at: unix_now(),
                        user_chosen: false,
                    },
                );
            }
            HOST.with(|h| {
                h.borrow_mut().downloads.insert(dl_id.clone(), dl.clone());
            });
            let _ = app_dl.emit("downloads-changed", ());

            // Progress: WebKit reports received bytes via received-data; without this the
            // Downloads UI stayed at 0% / 0 B for the whole download.
            let state_prog = state_dl.clone();
            let app_prog = app_dl.clone();
            let id_prog = dl_id.clone();
            let last_prog = std::cell::Cell::new(
                std::time::Instant::now() - std::time::Duration::from_secs(1),
            );
            dl.connect_received_data(move |dl, _len| {
                if last_prog.get().elapsed() < std::time::Duration::from_millis(250) {
                    return;
                }
                last_prog.set(std::time::Instant::now());
                let rec = dl.received_data_length() as i64;
                let tot = dl
                    .response()
                    .map(|r| webkit2gtk::URIResponseExt::content_length(&r) as i64)
                    .unwrap_or(0);
                let mut changed = false;
                {
                    let mut dls = state_prog.downloads.lock().unwrap();
                    if let Some(item) = dls.iter_mut().find(|d| d.id == id_prog) {
                        if rec > item.bytes_received {
                            item.bytes_received = rec;
                            changed = true;
                        }
                        if tot > 0 && item.total_bytes != tot {
                            item.total_bytes = tot;
                            changed = true;
                        }
                    }
                }
                if changed {
                    let _ = app_prog.emit("downloads-changed", ());
                }
            });

            // `failed` fires before `finished`: mark failed/cancelled downloads so they are not shown as completed
            let state_fail = state_dl.clone();
            let id_fail = dl_id.clone();
            dl.connect_failed(move |_, _err| {
                let mut dls = state_fail.downloads.lock().unwrap();
                if let Some(item) = dls.iter_mut().find(|d| d.id == id_fail) {
                    if item.state == "in_progress" {
                        item.state = "interrupted".to_string();
                    }
                }
            });

            let state_fin = state_dl.clone();
            let app_fin = app_dl.clone();
            let id_fin = dl_id.clone();
            dl.connect_finished(move |dl| {
                {
                    let mut dls = state_fin.downloads.lock().unwrap();
                    if let Some(item) = dls.iter_mut().find(|d| d.id == id_fin) {
                        if item.state == "in_progress" {
                            item.state = "completed".to_string();
                        }
                        // Final byte count (the last progress event may have been throttled).
                        let rec = dl.received_data_length() as i64;
                        if rec > item.bytes_received {
                            item.bytes_received = rec;
                        }
                        if item.total_bytes <= 0 {
                            item.total_bytes = item.bytes_received;
                        }
                    }
                }
                HOST.with(|h| {
                    h.borrow_mut().downloads.remove(&id_fin);
                });
                state_fin.save_downloads();
                let _ = app_fin.emit("downloads-changed", ());
            });

            dl.set_destination(&dest_str);
            true
        });
    });
}

fn ensure_context(
    app: &AppHandle,
    state: &Arc<SharedState>,
    incognito: bool,
    container_id: Option<&str>,
) -> WebContext {
    let eff_ephemeral = state.is_ghost_window || incognito;
    HOST.with(|h| {
        let mut host = h.borrow_mut();
        if eff_ephemeral {
            if let Some(ref c) = host.ephemeral_ctx {
                return c.clone();
            }
            let ctx = WebContext::new_ephemeral();
            configure_context_proxy_and_cookies(&ctx, state);
            attach_download_handler(&ctx, app.clone(), state.clone());
            host.ephemeral_ctx = Some(ctx.clone());
            ctx
        } else if let Some(cid) = container_id.and_then(crate::state::sanitize_container_id) {
            if let Some(c) = host.container_ctxs.get(&cid) {
                return c.clone();
            }
            let croot = data_dir().join("containers").join(&cid);
            let data_p = croot.join("data");
            let cache_p = croot.join("cache");
            let _ = std::fs::create_dir_all(&data_p);
            let _ = std::fs::create_dir_all(&cache_p);
            let dm = WebsiteDataManager::builder()
                .base_data_directory(data_p.to_string_lossy().as_ref())
                .base_cache_directory(cache_p.to_string_lossy().as_ref())
                .build();
            let ctx = WebContext::builder().website_data_manager(&dm).build();
            configure_context_proxy_and_cookies(&ctx, state);
            attach_download_handler(&ctx, app.clone(), state.clone());
            host.container_ctxs.insert(cid, ctx.clone());
            ctx
        } else {
            if let Some(ref c) = host.normal_ctx {
                return c.clone();
            }
            let profile_root = std::env::var("MOON_USER_DATA_DIR")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|_| data_dir().join("webkit-profile"));
            let data_p = profile_root.join("data");
            let cache_p = profile_root.join("cache");
            let _ = std::fs::create_dir_all(&data_p);
            let _ = std::fs::create_dir_all(&cache_p);
            let dm = WebsiteDataManager::builder()
                .base_data_directory(data_p.to_string_lossy().as_ref())
                .base_cache_directory(cache_p.to_string_lossy().as_ref())
                .build();
            let ctx = WebContext::builder().website_data_manager(&dm).build();
            configure_context_proxy_and_cookies(&ctx, state);
            attach_download_handler(&ctx, app.clone(), state.clone());
            host.normal_ctx = Some(ctx.clone());
            ctx
        }
    })
}

fn handle_script_message(app: &AppHandle, state: &Arc<SharedState>, tab_id: &str, raw_json: &str, current_url: &str) {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(raw_json) else {
        return;
    };
    let msg_type = val.get("type").and_then(|v| v.as_str()).unwrap_or("");
    match msg_type {
        "moon_middle_link" => {
            // Security: page scripts can call window.webkit.messageHandlers.moon.postMessage
            // directly, so the message must echo this WebView's token, carry an http(s) URL, and
            // claim one real native middle-button press on this WebView (one click = one tab).
            let url = val.get("url").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let token = val.get("token").and_then(|v| v.as_str());
            let allowed = HOST.with(|h| {
                let host = h.borrow();
                let Some(tab) = host.tabs.get(tab_id) else {
                    return false;
                };
                middle_link_request_valid(token, &tab.middle_token, &url)
                    && claim_middle_button_gesture(&tab.gestures)
            });
            if allowed {
                handle_middle_click_link(app, state, tab_id, &url);
            }
        }
        "moon_autofill_ready" => {
            // Security: never autofill in Private/Ghost tabs, when password autofill is disabled,
            // or without a recent real pointer/keyboard input on this WebView. Page script can send
            // this message directly, and a password written into the DOM is readable by that page.
            let tab_info = HOST.with(|h| {
                h.borrow()
                    .tabs
                    .get(tab_id)
                    .map(|t| (t.incognito, autofill_user_gesture_recent(&t.gestures)))
            });
            let Some((incognito, gesture_recent)) = tab_info else {
                return;
            };
            if incognito || state.is_ghost_window {
                return;
            }
            if !state.settings.lock().unwrap().password_autofill_enabled {
                return;
            }
            if !gesture_recent {
                return;
            }
            // Security: use the native WebKitGTK page URI, never an origin supplied by the page.
            let Some(origin) = extract_http_origin(current_url) else {
                return;
            };
            let creds = state
                .vault
                .lock()
                .unwrap()
                .find_for_origin(&origin)
                .first()
                .map(|c| (c.username.clone(), c.password.clone()));
            if let Some((username, password)) = creds {
                let js = build_autofill_js(&username, &password);
                HOST.with(|h| {
                    if let Some(tab) = h.borrow().tabs.get(tab_id) {
                        tab.webview.evaluate_javascript(
                                &js,
                                None,
                                None,
                                None::<&gtk::gio::Cancellable>,
                                |_| {},
                            );
                    }
                });
            }
        }
        "moon_translate_status" => {
            let _ = app.emit(
                "translate-status",
                serde_json::json!({
                    "tab_id": tab_id,
                    "status": val.get("status").and_then(|v| v.as_str()).unwrap_or(""),
                    "detail": val.get("detail").and_then(|v| v.as_str()).unwrap_or(""),
                }),
            );
        }
        "moon_tracker_blocked" => {
            let mut tabs = state.tabs.lock().unwrap();
            if let Some(t) = tabs.iter_mut().find(|t| t.id == tab_id) {
                t.blocked_count = t.blocked_count.saturating_add(1);
                t.trackers_blocked = t.trackers_blocked.saturating_add(1);
            }
            drop(tabs);
            let _ = app.emit("tabs-changed", ());
        }
        "moon_element_zapped" => {
            let page_url = state
                .tabs
                .lock()
                .unwrap()
                .iter()
                .find(|t| t.id == tab_id)
                .map(|t| t.url.clone())
                .unwrap_or_default();
            if let Some(host) = extract_host(&page_url) {
                let sel = val.get("selector").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                if !sel.is_empty() && sel.len() <= 256 && crate::adblock_engine::is_safe_css_selector(&sel) {
                    {
                        let mut map = state.custom_cosmetic_rules.lock().unwrap();
                        let entry = map.entry(host).or_default();
                        if !entry.contains(&sel) && entry.len() < 100 {
                            entry.push(sel);
                        }
                    }
                    state.persist();
                    let _ = app.emit("tabs-changed", ());
                }
            }
        }
        "moon_reader_prefs" => {
            let mut changed = false;
            {
                let mut s = state.settings.lock().unwrap();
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
            if changed { state.persist(); }
        }
        "moon_find_result" => {
            let _ = app.emit("find-result", val);
        }
        "moon_pip_result" => {
            let found = val.get("found").and_then(|v| v.as_bool()).unwrap_or(false);
            let active = val.get("active").and_then(|v| v.as_bool()).unwrap_or(false);
            let _ = app.emit("pip-status", serde_json::json!({ "found": found, "active": active }));
        }
        "moon_fp_blocked" => {
            let mut tabs = state.tabs.lock().unwrap();
            if let Some(t) = tabs.iter_mut().find(|t| t.id == tab_id) {
                t.blocked_count = t.blocked_count.saturating_add(1);
                t.fingerprinters_blocked = t.fingerprinters_blocked.saturating_add(1);
            }
            drop(tabs);
            emit_tabs_changed_throttled(&app);
        }
        "moon_cookie_banner_blocked" => {
            let mut tabs = state.tabs.lock().unwrap();
            if let Some(t) = tabs.iter_mut().find(|t| t.id == tab_id) {
                t.blocked_count = t.blocked_count.saturating_add(1);
                t.cookie_banners_blocked = t.cookie_banners_blocked.saturating_add(1);
            }
            drop(tabs);
            emit_tabs_changed_throttled(&app);
        }
        "moon_save_password" | "moon_login_submit" => {
            if state.is_ghost_window {
                return;
            }
            // Never offer to save passwords from Private tabs.
            let tab_incognito = HOST.with(|h| h.borrow().tabs.get(tab_id).map(|t| t.incognito).unwrap_or(true));
            if tab_incognito {
                return;
            }
            let Some(native_origin) = extract_http_origin(current_url) else {
                return;
            };
            let username = val.get("username").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
            let password = val.get("password").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if username.is_empty() || password.is_empty() {
                return;
            }
            let domain = extract_host(current_url).unwrap_or_default();
            let _ = app.emit(
                "save-password-prompt",
                SavePasswordPromptEvent {
                    origin: native_origin,
                    domain,
                    username,
                    password,
                },
            );
        }
        "moon_login_form_detected" => {
            if let Some(native_origin) = extract_http_origin(current_url) {
                *state.last_detected_login_origin.lock().unwrap() = Some(native_origin);
            }
        }
        _ => {}
    }
}

fn ensure_generic_cosmetic_sheet(host: &mut LinuxHost, state: &SharedState, force_rebuild: bool) {
    if force_rebuild || host.generic_cosmetic_sheet.is_none() {
        let cookie_on = {
            let s = state.settings.lock().unwrap();
            s.cookie_banners_enabled && s.adblock_enabled
        };
        host.generic_cosmetic_sheet = Some(build_generic_cosmetic_stylesheet(cookie_on));
    }
}

fn reapply_filters_to_all_tabs(state: &SharedState, force_rebuild_sheet: bool) {
    HOST.with(|h| {
        let mut host = h.borrow_mut();
        ensure_generic_cosmetic_sheet(&mut host, state, force_rebuild_sheet);
        let filters = host.content_filters.clone();
        let sheet = host.generic_cosmetic_sheet.clone();
        for (tid, tab) in host.tabs.iter_mut() {
            let url = tab
                .webview
                .uri()
                .map(|u| u.to_string())
                .filter(|u| !u.is_empty())
                .unwrap_or_else(|| {
                    state
                        .tabs
                        .lock()
                        .unwrap()
                        .iter()
                        .find(|t| t.id == *tid)
                        .map(|t| t.url.clone())
                        .unwrap_or_default()
                });
            let active = state.is_ghost_window || state.adblock.is_active_for_url(&url);
            attach_filters_to_ucm(&tab.ucm, active, &filters, sheet.as_ref());
            tab.filters_attached = active;
        }
    });
}

fn flush_pending_initial_loads_on_main_thread() {
    let to_load: Vec<(WebView, String)> = HOST.with(|h| {
        let mut host = h.borrow_mut();
        host.filters_initialized = true;
        let queued: Vec<(String, String)> = host.pending_initial_loads.drain(..).collect();
        queued
            .into_iter()
            .filter_map(|(tid, url)| {
                host.tabs
                    .get(&tid)
                    .map(|t| (t.webview.clone(), url))
            })
            .collect()
    });
    for (wv, url) in to_load {
        wv.load_uri(&url);
    }
}

pub fn sync_content_filters(app: &AppHandle, state: Arc<SharedState>) {
    let state_cb = state.clone();
    sync_full_filters(app.clone(), state, move |fp, handles| {
        // Callback always executes on the GTK main thread
        HOST.with(|h| {
            let mut host = h.borrow_mut();
            host.content_filters = handles;
            host.filters_fingerprint = Some(fp);
            host.filters_initialized = true;
        });
        reapply_filters_to_all_tabs(&state_cb, true);
        flush_pending_initial_loads_on_main_thread();
    });
}

fn create_linux_tab(
    app: AppHandle,
    state: Arc<SharedState>,
    tab_id: String,
    initial_url: String,
    incognito: bool,
    related: Option<&WebView>,
) -> WebView {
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
    let ctx = ensure_context(&app, &state, incognito, container_id.as_deref());
    let ucm = UserContentManager::new();
    let middle_token = new_middle_click_token();
    let gestures = Rc::new(TabGestures::default());
    let init_src = build_tab_init_script(&state, &middle_token);
    let script = UserScript::new(
        &init_src,
        UserContentInjectedFrames::AllFrames,
        UserScriptInjectionTime::Start,
        &[],
        &[],
    );
    ucm.add_script(&script);
    if !state.is_ghost_window {
        let pm = UserScript::new(
            PASSWORD_MANAGER_SCRIPT,
            UserContentInjectedFrames::TopFrame,
            UserScriptInjectionTime::End,
            &[],
            &[],
        );
        ucm.add_script(&pm);
    }

    let shields_active = state.is_ghost_window || state.adblock.is_active_for_url(&initial_url);
    let filters_ready = HOST.with(|h| {
        let mut host = h.borrow_mut();
        ensure_generic_cosmetic_sheet(&mut host, &state, false);
        attach_filters_to_ucm(
            &ucm,
            shields_active,
            &host.content_filters,
            host.generic_cosmetic_sheet.as_ref(),
        );
        host.filters_initialized
    });

    // A popup (window.open) is built as a *related* view: it shares the opener's web process,
    // WebKitWebContext and network session (cookies) and WebKit keeps `window.opener` intact.
    let webview = match related {
        Some(rel) => WebView::builder()
            .related_view(rel)
            .user_content_manager(&ucm)
            .build(),
        None => WebView::builder()
            .web_context(&ctx)
            .user_content_manager(&ucm)
            .build(),
    };

    webview.set_background_color(&gtk::gdk::RGBA::new(
        13.0 / 255.0,
        15.0 / 255.0,
        23.0 / 255.0,
        1.0,
    ));

    if let Some(settings) = WebViewExt::settings(&webview) {
        settings.set_enable_webgl(true);
        settings.set_enable_webaudio(true);
        settings.set_enable_media(true);
        settings.set_enable_mediasource(true);
        settings.set_enable_media_capabilities(true);
        settings.set_enable_page_cache(true);
        settings.set_javascript_can_access_clipboard(false);
        settings.set_enable_media_stream(!state.is_ghost_window);
        settings.set_enable_webrtc(!state.is_ghost_window);
    }

    // Gracefully handle missing GStreamer codecs and media permission requests (never crash or hang)
    {
        let is_ghost_perm = state.is_ghost_window;
        webview.connect_permission_request(move |_wv, req| {
            #[allow(deprecated)]
            if req.is::<InstallMissingMediaPluginsPermissionRequest>() {
                req.deny();
                return true;
            }
            if is_ghost_perm && req.is::<UserMediaPermissionRequest>() {
                req.deny();
                return true;
            }
            false
        });
    }

    // WebProcess crash/termination guard: keep browser UI alive and clear tab loading state
    {
        let app_term = app.clone();
        let state_term = state.clone();
        let tid_term = tab_id.clone();
        webview.connect_web_process_terminated(move |_wv, reason| {
            if std::env::var("MOON_DEBUG_LINUX").as_deref() == Ok("1") {
                eprintln!("[moon-linux:webproc] tab={} terminated: {:?}", tid_term, reason);
            }
            {
                let mut tabs = state_term.tabs.lock().unwrap();
                if let Some(t) = tabs.iter_mut().find(|t| t.id == tid_term) {
                    t.loading = false;
                }
            }
            let _ = app_term.emit("tabs-changed", ());
        });
    }

    // Script message handler ("moon") for privacy counters & password vault prompts
    {
        let app_msg = app.clone();
        let state_msg = state.clone();
        let tid_msg = tab_id.clone();
        let wv_weak = webview.downgrade();
        ucm.connect_script_message_received(Some("moon"), move |_m, msg| {
            if let (Some(wv), Some(js)) = (wv_weak.upgrade(), msg.js_value()) {
                let uri = wv.uri().map(|u| u.to_string()).unwrap_or_default();
                let payload = js.to_string();
                handle_script_message(&app_msg, &state_msg, &tid_msg, &payload, &uri);
            }
        });
        ucm.register_script_message_handler("moon");
    }

    // Count native WebKitGTK UserContentFilter blocked requests for the Shield badge (throttled IPC)
    {
        let app_res = app.clone();
        let state_res = state.clone();
        let tid_res = tab_id.clone();
        let last_emit = std::rc::Rc::new(std::cell::Cell::new(
            std::time::Instant::now()
                .checked_sub(std::time::Duration::from_secs(1))
                .unwrap_or_else(std::time::Instant::now),
        ));
        webview.connect_resource_load_started(move |_wv, resource, req| {
            let req_url = req.uri().map(|u| u.to_string()).unwrap_or_default();
            if req_url.is_empty() {
                return;
            }
            let app_f = app_res.clone();
            let state_f = state_res.clone();
            let tid_f = tid_res.clone();
            let last_emit_f = last_emit.clone();
            resource.connect_failed(move |_res, err| {
                let msg = err.message().to_lowercase();
                if !msg.contains("content blocker") && !msg.contains("rule list") {
                    return;
                }
                let cat = classify_blocked_request(&req_url, false);
                {
                    let mut tabs = state_f.tabs.lock().unwrap();
                    if let Some(t) = tabs.iter_mut().find(|t| t.id == tid_f) {
                        t.blocked_count = t.blocked_count.saturating_add(1);
                        match cat {
                            BlockCategory::Ad => t.ads_blocked = t.ads_blocked.saturating_add(1),
                            BlockCategory::Tracker => {
                                t.trackers_blocked = t.trackers_blocked.saturating_add(1)
                            }
                            BlockCategory::Fingerprinter => {
                                t.fingerprinters_blocked =
                                    t.fingerprinters_blocked.saturating_add(1)
                            }
                            BlockCategory::CookieBanner => {
                                t.cookie_banners_blocked =
                                    t.cookie_banners_blocked.saturating_add(1)
                            }
                            BlockCategory::Malware => {
                                t.trackers_blocked = t.trackers_blocked.saturating_add(1)
                            }
                        }
                    }
                }
                let now = std::time::Instant::now();
                if now.duration_since(last_emit_f.get()) >= std::time::Duration::from_millis(180) {
                    last_emit_f.set(now);
                    let _ = app_f.emit("tabs-changed", ());
                }
            });
        });
    }

    // Navigation & policy guard: Ghost fail-closed, file:// block, tracking param strip, SafeGuard, HTTPS-Only
    {
        let app_pol = app.clone();
        let state_pol = state.clone();
        let tid_pol = tab_id.clone();
        webview.connect_decide_policy(move |wv, decision, dtype| {
            if dtype != PolicyDecisionType::NavigationAction
                && dtype != PolicyDecisionType::NewWindowAction
            {
                return false;
            }
            let Some(nav_pol) = decision.dynamic_cast_ref::<NavigationPolicyDecision>() else {
                return false;
            };
            let Some(nav_act) = nav_pol.navigation_action() else {
                return false;
            };
            let Some(req) = nav_act.request() else {
                return false;
            };
            let Some(uri_gs) = req.uri() else {
                return false;
            };
            let uri = uri_gs.to_string();

            if is_blocked_navigation_scheme(&uri) && !state_pol.is_allowed_cli_file_url(&uri) {
                decision.ignore();
                return true;
            }
            if state_pol.is_ghost_window && !state_pol.is_tor_ready() {
                decision.ignore();
                return true;
            }

            // New-window requests continue to the `create` signal below, which opens them as a
            // related MoonBrowser tab so window.opener (OAuth / sign-in popups) keeps working.
            if dtype == PolicyDecisionType::NewWindowAction {
                return false;
            }

            if uri.starts_with("http://") || uri.starts_with("https://") {
                let (strip_on, amp_on, https_only) = {
                    let s = state_pol.settings.lock().unwrap();
                    (s.strip_tracking_params, s.redirect_amp, s.https_only)
                };
                if state_pol.adblock.is_active_for_url(&uri) {
                    let (clean_uri, changed) = sanitize_navigation_url(&uri, strip_on, amp_on);
                    if changed && clean_uri != uri {
                        decision.ignore();
                        wv.load_uri(&clean_uri);
                        return true;
                    }
                }
                let host = extract_host(&uri).unwrap_or_default();
                let sg_allowed = !host.is_empty()
                    && state_pol
                        .safeguard_allowed_hosts
                        .lock()
                        .unwrap()
                        .contains(&host);
                let safeguard_on = state_pol.settings.lock().unwrap().safeguard_enabled;
                if safeguard_on && !sg_allowed {
                    if let Some(hit) = state_pol.safeguard.check_navigation(&uri) {
                        decision.ignore();
                        let ev = crate::safeguard::SafeGuardWarningEvent {
                            tab_id: tid_pol.clone(),
                            url: uri,
                            host,
                            kind: hit.kind.to_string(),
                            title: hit.title.to_string(),
                            detail: hit.detail,
                            code: hit.code.to_string(),
                        };
                        state_pol.last_safeguard_block.lock().unwrap().replace(ev.clone());
                        let _ = app_pol.emit("safeguard-warning", ev);
                        return true;
                    }
                }
                if https_only && uri.starts_with("http://") {
                    let allowed = state_pol
                        .http_allowed_hosts
                        .lock()
                        .unwrap()
                        .contains(&host);
                    if !allowed && !host.is_empty() {
                        decision.ignore();
                        state_pol.last_https_warning.lock().unwrap().replace(uri.clone());
                        let _ = app_pol.emit(
                            "https-warning",
                            HttpsWarningEvent {
                                tab_id: tid_pol.clone(),
                                url: uri,
                                host,
                            },
                        );
                        return true;
                    }
                }
            }

            // Dynamically attach/detach compiled UserContentFilters if per-site shield state changed
            let target_shields =
                state_pol.is_ghost_window || state_pol.adblock.is_active_for_url(&uri);
            HOST.with(|h| {
                let mut host = h.borrow_mut();
                let filters = host.content_filters.clone();
                let sheet = host.generic_cosmetic_sheet.clone();
                if let Some(tab) = host.tabs.get_mut(&tid_pol) {
                    if tab.filters_attached != target_shields {
                        attach_filters_to_ucm(&tab.ucm, target_shields, &filters, sheet.as_ref());
                        tab.filters_attached = target_shields;
                    }
                }
            });

            decision.use_();
            true
        });
    }

    // Load state + title + history + cosmetic CSS + Force Dark + per-site zoom
    {
        let app_lc = app.clone();
        let state_lc = state.clone();
        let tid_lc = tab_id.clone();
        webview.connect_load_changed(move |wv, ev| {
            let cur_url = wv.uri().map(|u| u.to_string()).unwrap_or_default();
            let cur_title = wv.title().map(|t| t.to_string()).unwrap_or_default();
            let can_back = wv.can_go_back();
            let can_fwd = wv.can_go_forward();
            let loading = matches!(ev, LoadEvent::Started | LoadEvent::Redirected | LoadEvent::Committed);
            {
                let mut tabs = state_lc.tabs.lock().unwrap();
                if let Some(t) = tabs.iter_mut().find(|t| t.id == tid_lc) {
                    t.loading = loading;
                    t.sleeping = false;
                    if ev == LoadEvent::Started {
                        t.blocked_count = 0;
                        t.ads_blocked = 0;
                        t.trackers_blocked = 0;
                        t.fingerprinters_blocked = 0;
                        t.cookie_banners_blocked = 0;
                    }
                    if !cur_url.is_empty() {
                        t.url = cur_url.clone();
                    }
                    if !cur_title.is_empty() {
                        t.title = cur_title.clone();
                    }
                    t.can_go_back = can_back;
                    t.can_go_forward = can_fwd;
                }
            }
            if matches!(ev, LoadEvent::Committed | LoadEvent::Finished) {
                ensure_linux_window_visible(&app_lc, "load");
                let selectors = state_lc.adblock.cosmetic_selectors_for_url(&cur_url);
                let cos_js = build_cosmetic_inject_js(&selectors);
                if !cos_js.is_empty() {
                    wv.run_javascript(&cos_js, None::<&gtk::gio::Cancellable>, |_| {});
                }
                if let Some(h_name) = extract_host(&cur_url) {
                    let custom_sels = state_lc
                        .custom_cosmetic_rules
                        .lock()
                        .unwrap()
                        .get(&h_name)
                        .cloned();
                    if let Some(sels) = custom_sels {
                        let cjs = build_custom_cosmetic_inject_js(&sels);
                        if !cjs.is_empty() {
                            wv.run_javascript(&cjs, None::<&gtk::gio::Cancellable>, |_| {});
                        }
                    }
                }
            }
            if ev == LoadEvent::Finished {
                if !incognito
                    && !state_lc.is_ghost_window
                    && (cur_url.starts_with("http://") || cur_url.starts_with("https://"))
                {
                    state_lc.record_history(&cur_title, &cur_url);
                }
                if let Some(host) = extract_host(&cur_url) {
                    let zoom = state_lc
                        .site_zoom
                        .lock()
                        .unwrap()
                        .get(&host)
                        .copied()
                        .unwrap_or(1.0);
                    wv.set_zoom_level(zoom);
                    if state_lc.force_dark_domains.lock().unwrap().contains(&host) {
                        let fd = build_force_dark_js(true);
                        wv.run_javascript(&fd, None::<&gtk::gio::Cancellable>, |_| {});
                    }
                }
                if state_lc.settings.lock().unwrap().hover_converter_enabled {
                    wv.run_javascript(HOVER_CONVERTER_SCRIPT, None::<&gtk::gio::Cancellable>, |_| {});
                }
                if !state_lc.is_ghost_window && state_lc.userscripts.has_enabled_scripts() {
                    for us_js in state_lc.userscripts.scripts_for_url(
                        &cur_url,
                        &["document-start", "document-end", "document-idle"],
                    ) {
                        wv.run_javascript(&us_js, None::<&gtk::gio::Cancellable>, |_| {});
                    }
                }
            }
            let _ = app_lc.emit("tabs-changed", ());
        });
    }

    {
        let app_t = app.clone();
        let state_t = state.clone();
        let tid_t = tab_id.clone();
        webview.connect_title_notify(move |wv| {
            if let Some(title) = wv.title() {
                let mut tabs = state_t.tabs.lock().unwrap();
                if let Some(t) = tabs.iter_mut().find(|t| t.id == tid_t) {
                    t.title = title.to_string();
                }
                drop(tabs);
                let _ = app_t.emit("tabs-changed", ());
            }
        });
    }

    {
        let app_fs_in = app.clone();
        let tid_fs_in = tab_id.clone();
        webview.connect_enter_fullscreen(move |_| {
            set_linux_html_fullscreen(&app_fs_in, &tid_fs_in, true);
            true
        });
        let app_fs_out = app.clone();
        let tid_fs_out = tab_id.clone();
        webview.connect_leave_fullscreen(move |_| {
            set_linux_html_fullscreen(&app_fs_out, &tid_fs_out, false);
            true
        });
    }

    // Right-click menu: add MoonBrowser actions (background / private tab, web search, translate)
    {
        let app_cm = app.clone();
        let state_cm = state.clone();
        let tab_cm = tab_id.clone();
        webview.connect_context_menu(move |_wv, menu, _ev, hit| {
            let lang = state_cm.settings.lock().unwrap().ui_language.clone();
            let tr = |en: &str, tr_s: &str| crate::i18n::menu_label(&lang, en, tr_s);
            let mut custom: Vec<(String, &'static str, String)> = Vec::new();
            if hit.context_is_link() {
                if let Some(link) = hit.link_uri() {
                    let link = link.to_string();
                    if link.starts_with("http://") || link.starts_with("https://") {
                        custom.push((tr("Open link in background tab", "Bağlantıyı arka plan sekmesinde aç"), "open_bg", link.clone()));
                        if !state_cm.is_ghost_window {
                            custom.push((tr("Open link in Private tab", "Bağlantıyı Gizli sekmede aç"), "open_private", link));
                        }
                    }
                }
            }
            if !hit.context_is_editable() {
                if hit.context_is_selection() {
                    // Selected text is read by the UI from the page (WebKitGTK does not expose it here)
                    custom.push((tr("Search the web for selection", "Seçili metni web'de ara"), "search_selection", String::new()));
                }
                custom.push((tr("Translate page", "Sayfayı çevir"), "translate", String::new()));
            }
            if custom.is_empty() {
                return false;
            }
            menu.append(&webkit2gtk::ContextMenuItem::new_separator());
            for (idx, (label, action, payload)) in custom.into_iter().enumerate() {
                let act = gtk::gio::SimpleAction::new(&format!("moon-cm-{}", idx), None);
                let app_sel = app_cm.clone();
                let tab_sel = tab_cm.clone();
                act.connect_activate(move |_, _| {
                    let _ = app_sel.emit(
                        "page-context-action",
                        serde_json::json!({ "action": action, "payload": payload, "tab_id": tab_sel }),
                    );
                });
                menu.append(&webkit2gtk::ContextMenuItem::from_gaction(&act, &label, None));
            }
            false
        });
    }

    // window.open() / target=_blank -> related tab in the same context; window.close() -> close tab
    {
        let app_cr = app.clone();
        let state_cr = state.clone();
        webview.connect_create(move |wv, action| {
            let target_uri = action
                .request()
                .and_then(|r| r.uri())
                .map(|s| s.to_string())
                .unwrap_or_default();
            let opener_uri = wv.uri().map(|s| s.to_string()).unwrap_or_default();
            let block_popunders = state_cr.settings.lock().unwrap().block_popunders;
            if block_popunders && crate::popup_guard::should_block_popup(&target_uri, &opener_uri, &state_cr.adblock) {
                return None;
            }
            // Security: while the popup blocker is on, refuse popups WebKitGTK reports were not
            // opened by a real user gesture (script window.open on load/timers).
            if block_popunders && !action.is_user_gesture() {
                return None;
            }
            let incog_new = state_cr.is_ghost_window || incognito;
            // target=_blank link clicks follow the "switch to new tabs" setting; script popups
            // (sign-in flows) always come to front.
            let is_link = action.navigation_type() == webkit2gtk::NavigationType::LinkClicked;
            let background = is_link && !state_cr.settings.lock().unwrap().switch_to_new_tabs;
            let new_id = if background {
                state_cr.create_tab_meta_background("about:blank".to_string(), incog_new)
            } else {
                state_cr.create_tab_meta("about:blank".to_string(), incog_new, false)
            };
            let popup = create_linux_tab(
                app_cr.clone(),
                state_cr.clone(),
                new_id.clone(),
                String::new(),
                incog_new,
                Some(wv),
            );
            if !background {
                activate_tab(&app_cr, state_cr.clone(), new_id);
            }
            let _ = app_cr.emit("tabs-changed", ());
            Some(popup.upcast::<gtk::Widget>())
        });
        let app_cl = app.clone();
        let tid_cl = tab_id.clone();
        webview.connect_close(move |_| {
            let _ = app_cl.emit("popup-close-request", tid_cl.clone());
        });
    }

    let overlay = HOST.with(|h| {
        let mut host = h.borrow_mut();
        host.tabs.insert(
            tab_id.clone(),
            LinuxTab {
                webview: webview.clone(),
                ucm,
                incognito,
                filters_attached: shields_active,
                middle_token,
                gestures: gestures.clone(),
            },
        );
        host.overlay.clone()
    });
    if let Some(ov) = overlay {
        ov.add_overlay(&webview);
    }
    apply_bounds_on_main_thread();

    // Native user-input tracking. WebKitGTK delivers real pointer/keyboard events to the widget;
    // page script cannot synthesize GTK events, so these timestamps prove a real user gesture.
    {
        let g = gestures.clone();
        webview.connect_button_press_event(move |_w, ev| {
            let now = gesture_clock_ms();
            g.last_input_ms.set(now);
            if ev.button() == 2
                && matches!(
                    ev.event_type(),
                    gtk::gdk::EventType::ButtonPress
                )
            {
                g.middle_seq.set(g.middle_seq.get().saturating_add(1));
                g.middle_last_ms.set(now);
            }
            gtk::glib::Propagation::Proceed
        });
        let g = gestures.clone();
        webview.connect_button_release_event(move |_w, ev| {
            if ev.button() == 2 {
                g.middle_last_ms.set(gesture_clock_ms());
            }
            gtk::glib::Propagation::Proceed
        });
        let g = gestures.clone();
        webview.connect_key_press_event(move |_w, _ev| {
            g.last_input_ms.set(gesture_clock_ms());
            gtk::glib::Propagation::Proceed
        });
        // Touchscreens: a tap is a real user gesture for password autofill.
        webview.connect_touch_event(move |_w, ev| {
            if ev.event_type() == gtk::gdk::EventType::TouchBegin {
                gestures.last_input_ms.set(gesture_clock_ms());
            }
            gtk::glib::Propagation::Proceed
        });
    }

    if !initial_url.is_empty() && !crate::state::is_internal_page(&initial_url) {
        if shields_active && !filters_ready {
            HOST.with(|h| {
                h.borrow_mut()
                    .pending_initial_loads
                    .push((tab_id.clone(), initial_url.clone()));
            });
        } else {
            webview.load_uri(&initial_url);
        }
    }
    webview
}

pub fn init_host_from_main_window(app: &AppHandle) -> Result<(), String> {
    let app_cb = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(win) = app_cb.get_webview_window("main") else {
            return;
        };
        let Ok(gtk_win) = win.gtk_window() else {
            return;
        };
        let Ok(vbox) = win.default_vbox() else {
            return;
        };

        // Wrap the existing Tauri chrome WebView inside a gtk::Overlay so tab WebKitGTK views
        // are positioned cleanly via get-child-position while chrome (title bar, tab strip, toolbar)
        // remains intact and interactive.
        let overlay = gtk::Overlay::new();
        overlay.set_hexpand(true);
        overlay.set_vexpand(true);

        let children = vbox.children();
        if let Some(chrome_child) = children.first().cloned() {
            vbox.remove(&chrome_child);
            chrome_child.set_hexpand(true);
            chrome_child.set_vexpand(true);
            overlay.add(&chrome_child);
            chrome_child.show_all();
        }
        vbox.pack_start(&overlay, true, true, 0);
        overlay.show_all();
        vbox.show_all();

        overlay.connect_get_child_position(|_ov, widget| {
            HOST.with(|h| h.try_borrow().ok().and_then(|host| rect_for_overlay_widget(&host, widget)))
        });

        gtk_win.connect_configure_event(|_, _| {
            apply_bounds_on_main_thread();
            false
        });

        {
            let app_key = app_cb.clone();
            gtk_win.connect_key_press_event(move |_, ev| {
                let kv = ev.keyval();
                if kv == gtk::gdk::keys::constants::F11 {
                    toggle_fullscreen(&app_key);
                    return gtk::glib::Propagation::Stop;
                }
                if kv == gtk::gdk::keys::constants::Escape {
                    let only_browser_fs = HOST.with(|h| {
                        h.try_borrow()
                            .map(|host| host.browser_fullscreen && host.html_fullscreen_tab_id.is_none())
                            .unwrap_or(false)
                    });
                    if only_browser_fs {
                        exit_fullscreen(&app_key);
                        return gtk::glib::Propagation::Stop;
                    }
                }
                gtk::glib::Propagation::Proceed
            });
        }

        gtk_win.show_all();
        gtk_win.present();
        let _ = win.show();

        HOST.with(|h| {
            let mut host = h.borrow_mut();
            host.gtk_window = Some(gtk_win);
            host.overlay = Some(overlay);
        });
        apply_bounds_on_main_thread();

        // Boot native WebKitGTK starter filter immediately (~10 ms) so millisecond-0 navigations
        // are already protected before full 14-list cache loads/compiles.
        if let Some(store) = FilterStoreHandle::new(&data_dir().join("webkit-filters")) {
            let app_st = app_cb.clone();
            init_starter_filter_on_main_thread(&store, move |handles| {
                let already_full = HOST.with(|h| h.borrow().filters_fingerprint.is_some());
                if !already_full && !handles.is_empty() {
                    HOST.with(|h| {
                        h.borrow_mut().content_filters = handles;
                    });
                    if let Some(st) = app_st.try_state::<Arc<SharedState>>() {
                        reapply_filters_to_all_tabs(&st, false);
                    }
                }
                flush_pending_initial_loads_on_main_thread();
            });
        } else {
            flush_pending_initial_loads_on_main_thread();
        }
        // Safety fallback: never delay initial tab navigation more than 350 ms
        gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(350), || {
            flush_pending_initial_loads_on_main_thread();
        });

        // Ensure window is mapped & laid out on first idle and via a 2-second fallback timer
        let app_idle = app_cb.clone();
        gtk::glib::idle_add_local_once(move || {
            ensure_linux_window_visible(&app_idle, "idle");
        });
        let app_timer = app_cb.clone();
        gtk::glib::timeout_add_local_once(std::time::Duration::from_secs(2), move || {
            ensure_linux_window_visible(&app_timer, "fallback_2s");
        });
    });
    Ok(())
}

pub fn sync_bounds_now_on_main_thread() {
    apply_bounds_on_main_thread();
}

pub fn notify_window_moved(_app: &AppHandle) {}

pub fn update_layout(app: &AppHandle, insets: Option<LayoutInsets>) {
    let _ = app.run_on_main_thread(move || {
        HOST.with(|h| {
            let mut host = h.borrow_mut();
            if let Some(ins) = insets {
                host.insets = ins;
            }
        });
        apply_bounds_on_main_thread();
    });
}

pub fn set_split_tab(app: &AppHandle, state: Arc<SharedState>, secondary_id: Option<String>) {
    let app_cb = app.clone();
    let _ = app.run_on_main_thread(move || {
        let create_info = HOST.with(|h| {
            let mut host = h.borrow_mut();
            host.secondary_tab_id = secondary_id.clone();
            secondary_id.and_then(|sid| {
                if host.tabs.contains_key(&sid) {
                    None
                } else {
                    let tabs = state.tabs.lock().unwrap();
                    tabs.iter()
                        .find(|t| t.id == sid && !crate::state::is_internal_page(&t.url))
                        .map(|t| (sid, t.url.clone(), t.incognito))
                }
            })
        });
        apply_bounds_on_main_thread();
        if let Some((sid, url, incog)) = create_info {
            create_linux_tab(app_cb, state, sid, url, incog, None);
        }
    });
}

pub fn flush_pending_ghost_navs(app: &AppHandle, state: Arc<SharedState>) {
    let app_cb = app.clone();
    let _ = app.run_on_main_thread(move || {
        if !state.is_tor_ready() {
            return;
        }
        let queued: Vec<(String, String)> = HOST.with(|h| {
            h.borrow_mut().pending_ghost_navs.drain().collect()
        });
        for (tid, url) in queued {
            navigate_tab(&app_cb, state.clone(), tid, url);
        }
    });
}

/// Move keyboard focus from a tab WebView back into the browser UI (address bar on new tab).
pub fn focus_chrome_ui(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.with_webview(|wv| {
            wv.inner().grab_focus();
        });
    }
}

pub fn activate_tab(app: &AppHandle, state: Arc<SharedState>, tab_id: String) {
    let app_cb = app.clone();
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
            });
            apply_bounds_on_main_thread();
            let _ = app_cb.emit("tabs-changed", ());
            return;
        }
        let (needs_create, exit_fs_tab) = HOST.with(|h| {
            let mut host = h.borrow_mut();
            let prev_fs = if host.html_fullscreen_tab_id.as_deref() != Some(tab_id.as_str()) {
                host.html_fullscreen_tab_id.take()
            } else {
                None
            };
            host.active_tab_id = Some(tab_id.clone());
            host.active_is_ntp = is_ntp;
            (!is_ntp && !host.tabs.contains_key(&tab_id), prev_fs)
        });
        if let Some(prev_tid) = exit_fs_tab {
            exit_linux_html_fullscreen_js_in_tab(&prev_tid);
            sync_linux_fullscreen_on_main_thread(&app_cb);
        } else {
            apply_bounds_on_main_thread();
        }
        if woke_up {
            let _ = app_cb.emit("tabs-changed", ());
        }
        if needs_create {
            let eff_incog = state.is_ghost_window || incognito;
            create_linux_tab(app_cb, state, tab_id, url, eff_incog, None);
        }
    });
}

pub fn navigate_tab(app: &AppHandle, state: Arc<SharedState>, tab_id: String, raw_url: String) {
    let app_cb = app.clone();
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
                }
                t.incognito
            } else {
                false
            }
        };

        if state.is_ghost_window && !is_ntp && !state.is_tor_ready() {
            HOST.with(|h| {
                let mut host = h.borrow_mut();
                host.pending_ghost_navs.insert(tab_id.clone(), url);
                if host.active_tab_id.as_deref() == Some(tab_id.as_str()) {
                    host.active_is_ntp = false;
                }
            });
            apply_bounds_on_main_thread();
            let _ = app_cb.emit("tabs-changed", ());
            return;
        }

        let existing = HOST.with(|h| {
            let mut host = h.borrow_mut();
            if host.active_tab_id.as_deref() == Some(tab_id.as_str()) {
                host.active_is_ntp = is_ntp;
            }
            host.tabs.get(&tab_id).map(|t| t.webview.clone())
        });
        apply_bounds_on_main_thread();

        if is_ntp {
            let _ = app_cb.emit("tabs-changed", ());
            return;
        }

        if let Some(wv) = existing {
            wv.load_uri(&url);
        } else {
            let eff_incog = state.is_ghost_window || incognito;
            create_linux_tab(app_cb.clone(), state, tab_id, url, eff_incog, None);
        }
        let _ = app_cb.emit("tabs-changed", ());
    });
}

pub fn refresh_init_scripts(app: &AppHandle, state: Arc<SharedState>, reload_tab_id: Option<String>) {
    let is_ghost = state.is_ghost_window;
    let _ = app.run_on_main_thread(move || {
        reapply_filters_to_all_tabs(&state, true);
        HOST.with(|h| {
            let host = h.borrow();
            for (tid, tab) in &host.tabs {
                tab.ucm.remove_all_scripts();
                let script_src = build_tab_init_script(&state, &tab.middle_token);
                let script = UserScript::new(
                    &script_src,
                    UserContentInjectedFrames::AllFrames,
                    UserScriptInjectionTime::Start,
                    &[],
                    &[],
                );
                tab.ucm.add_script(&script);
                if !is_ghost {
                    let pm = UserScript::new(
                        PASSWORD_MANAGER_SCRIPT,
                        UserContentInjectedFrames::TopFrame,
                        UserScriptInjectionTime::End,
                        &[],
                        &[],
                    );
                    tab.ucm.add_script(&pm);
                }
                if reload_tab_id.as_deref() == Some(tid.as_str()) {
                    tab.webview.reload();
                }
            }
        });
    });
}

pub fn go_back(app: &AppHandle, tab_id: String) {
    let _ = app.run_on_main_thread(move || {
        HOST.with(|h| {
            if let Some(t) = h.borrow().tabs.get(&tab_id) {
                t.webview.go_back();
            }
        });
    });
}

pub fn go_forward(app: &AppHandle, tab_id: String) {
    let _ = app.run_on_main_thread(move || {
        HOST.with(|h| {
            if let Some(t) = h.borrow().tabs.get(&tab_id) {
                t.webview.go_forward();
            }
        });
    });
}

pub fn reload_tab(app: &AppHandle, tab_id: String) {
    let _ = app.run_on_main_thread(move || {
        HOST.with(|h| {
            if let Some(t) = h.borrow().tabs.get(&tab_id) {
                t.webview.reload();
            }
        });
    });
}

pub fn stop_tab(app: &AppHandle, tab_id: String) {
    let _ = app.run_on_main_thread(move || {
        HOST.with(|h| {
            if let Some(t) = h.borrow().tabs.get(&tab_id) {
                t.webview.stop_loading();
            }
        });
    });
}

pub fn set_tab_muted(app: &AppHandle, tab_id: String, muted: bool) {
    let _ = app.run_on_main_thread(move || {
        HOST.with(|h| {
            if let Some(t) = h.borrow().tabs.get(&tab_id) {
                t.webview.set_is_muted(muted);
            }
        });
    });
}

pub fn set_tab_zoom(app: &AppHandle, tab_id: String, zoom: f64) {
    let _ = app.run_on_main_thread(move || {
        HOST.with(|h| {
            if let Some(t) = h.borrow().tabs.get(&tab_id) {
                t.webview.set_zoom_level(zoom);
            }
        });
    });
}

pub fn print_active_tab(app: &AppHandle) {
    let _ = app.run_on_main_thread(move || {
        HOST.with(|h| {
            let host = h.borrow();
            if let Some(ref active) = host.active_tab_id {
                if let Some(t) = host.tabs.get(active) {
                    let op = PrintOperation::new(&t.webview);
                    op.run_dialog(None::<&gtk::Window>);
                }
            }
        });
    });
}

pub async fn save_active_tab_pdf(app: AppHandle, _path: String) -> Result<(), String> {
    print_active_tab(&app);
    Ok(())
}

pub async fn capture_active_tab_screenshot(
    _app: AppHandle,
    _path: String,
    _full_page: bool,
) -> Result<String, String> {
    Err("Page screenshot capture is currently Windows-only; use your Linux screenshot tool.".to_string())
}

pub fn pause_download(_app: &AppHandle, _state: Arc<SharedState>, _dl_id: String) {}
pub fn resume_download(_app: &AppHandle, _state: Arc<SharedState>, _dl_id: String) {}

pub fn cancel_download(app: &AppHandle, state: Arc<SharedState>, dl_id: String) {
    let app_cb = app.clone();
    let _ = app.run_on_main_thread(move || {
        HOST.with(|h| {
            if let Some(dl) = h.borrow_mut().downloads.remove(&dl_id) {
                dl.cancel();
            }
        });
        {
            let mut dls = state.downloads.lock().unwrap();
            if let Some(item) = dls.iter_mut().find(|d| d.id == dl_id) {
                item.state = "cancelled".to_string();
            }
        }
        state.save_downloads();
        let _ = app_cb.emit("downloads-changed", ());
    });
}

pub fn close_tab_controller(app: &AppHandle, tab_id: String) {
    let app_cb = app.clone();
    let _ = app.run_on_main_thread(move || {
        let (removed, exited_fs) = HOST.with(|h| {
            let mut host = h.borrow_mut();
            host.pending_ghost_navs.remove(&tab_id);
            let was_fs = host.html_fullscreen_tab_id.as_deref() == Some(tab_id.as_str());
            if was_fs {
                host.html_fullscreen_tab_id = None;
            }
            (host.tabs.remove(&tab_id).map(|tab| (tab, host.overlay.clone())), was_fs)
        });
        if let Some((tab, ov)) = removed {
            if let Some(ov) = ov {
                ov.remove(&tab.webview);
            }
            unsafe {
                tab.webview.destroy();
            }
        }
        if exited_fs {
            sync_linux_fullscreen_on_main_thread(&app_cb);
        }
    });
}

pub fn recreate_tab_controller(app: &AppHandle, state: Arc<SharedState>, tab_id: String) {
    close_tab_controller(app, tab_id.clone());
    activate_tab(app, state, tab_id);
}

pub fn suspend_background_tabs(app: &AppHandle, state: Arc<SharedState>) {
    let active_id = state.active_tab_id.lock().unwrap().clone();
    let secondary_id = state.secondary_tab_id.lock().unwrap().clone();
    let to_sleep: Vec<String> = {
        let mut tabs = state.tabs.lock().unwrap();
        let mut ids = Vec::new();
        for t in tabs.iter_mut() {
            if active_id.as_deref() != Some(t.id.as_str())
                && secondary_id.as_deref() != Some(t.id.as_str())
                && !t.pinned
                && !t.playing_audio
                && !t.sleeping
            {
                t.sleeping = true;
                ids.push(t.id.clone());
            }
        }
        ids
    };
    for id in to_sleep {
        close_tab_controller(app, id);
    }
    let _ = app.emit("tabs-changed", ());
}

pub fn sleep_tab_controller(app: &AppHandle, state: Arc<SharedState>, tab_id: String) {
    let app2 = app.clone();
    let _ = app.run_on_main_thread(move || {
        let wv = HOST.with(|h| {
            let host = h.borrow();
            if host.active_tab_id.as_deref() == Some(tab_id.as_str()) {
                return None;
            }
            host.tabs.get(&tab_id).map(|t| t.webview.clone())
        });
        let Some(wv) = wv else { return };
        // Never throw away something the user typed (flag set only by real keystrokes).
        wv.run_javascript(
            "window.__moonTyped === true",
            None::<&gtk::gio::Cancellable>,
            move |res| {
                let typed = res
                    .ok()
                    .and_then(|r| r.js_value())
                    .map(|v| v.to_string() == "true")
                    .unwrap_or(true);
                let still_bg = HOST.with(|h| h.borrow().active_tab_id.as_deref() != Some(tab_id.as_str()));
                if typed || !still_bg {
                    return;
                }
                {
                    let mut tabs = state.tabs.lock().unwrap();
                    if let Some(t) = tabs.iter_mut().find(|t| t.id == tab_id) {
                        t.sleeping = true;
                    }
                }
                close_tab_controller(&app2, tab_id.clone());
                let _ = app2.emit("tabs-changed", ());
            },
        );
    });
}

pub fn eval_in_tab(app: &AppHandle, tab_id: String, script: String) {
    let _ = app.run_on_main_thread(move || {
        HOST.with(|h| {
            if let Some(t) = h.borrow().tabs.get(&tab_id) {
                t.webview.run_javascript(&script, None::<&gtk::gio::Cancellable>, |_| {});
            }
        });
    });
}

pub fn eval_in_active_tab(app: &AppHandle, script: String) {
    let _ = app.run_on_main_thread(move || {
        HOST.with(|h| {
            let host = h.borrow();
            if let Some(ref active) = host.active_tab_id {
                if let Some(t) = host.tabs.get(active) {
                    t.webview.run_javascript(&script, None::<&gtk::gio::Cancellable>, |_| {});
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

pub fn import_cookies_cdp(_app: &AppHandle, _cookies: Vec<crate::importer::ImportedCookie>) {
    // WebKitGTK does not expose a direct programmatic cookie-injection API without C FFI;
    // cookies remain optional (default OFF) and other data types import directly.
}

pub async fn dump_session_cookies(_app: AppHandle) -> Vec<crate::importer::ImportedCookie> {
    Vec::new()
}

pub fn queue_session_cookies(_cookies: Vec<crate::importer::ImportedCookie>) {}


// Linux keeps its native menus; these are no-ops so shared commands compile.
#[allow(dead_code)]
pub const MIDDLE_CLICK_SCRIPT: &str = r#"(function () {
  if (window.__moonMiddleInit) return;
  Object.defineProperty(window, '__moonMiddleInit', { value: true });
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
  // window/DOM), and the bridge function, JSON.stringify and Reflect.apply are captured at
  // document-start, before any page script can wrap or replace them to read the token.
  const TOKEN = '__MOON_MIDDLE_TOKEN__';
  const jsonStringify = JSON.stringify;
  const reflectApply = Reflect.apply;
  const wkBridge = window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.moon;
  const postWk = wkBridge && typeof wkBridge.postMessage === 'function' ? wkBridge.postMessage : null;
  // Sends a pre-built JSON string through the captured bridge function via captured Reflect.apply,
  // so page-replaced Function.prototype.call / apply can never observe the payload.
  const post = (s) => { try { if (postWk) reflectApply(postWk, wkBridge, [s]); } catch (err) {} };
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
})();"#;

/// Page scripts can call the WebKitGTK message handler directly, so moon_middle_link must prove it
/// came from our script by echoing this token. Each tab gets its own, so a token leaked from one
/// tab is useless in another.
fn new_middle_click_token() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The middle-click script with this WebView's token baked into its closed IIFE.
fn middle_click_script(token: &str) -> String {
    MIDDLE_CLICK_SCRIPT.replace("__MOON_MIDDLE_TOKEN__", token)
}

/// Native input history of one WebView, written by its GTK event handlers (GTK main thread).
#[derive(Default)]
struct TabGestures {
    /// Real pointer/keyboard input seen on this WebView (password autofill gate).
    last_input_ms: Cell<u64>,
    /// Last native middle-button press/release.
    middle_last_ms: Cell<u64>,
    /// Monotonic count of native middle-button presses.
    middle_seq: Cell<u64>,
    /// Middle-button presses already used by accepted moon_middle_link messages.
    middle_consumed: Cell<u64>,
}

const MIDDLE_GESTURE_WINDOW_MS: u64 = 1500;
const AUTOFILL_GESTURE_WINDOW_MS: u64 = 5000;

fn gesture_clock_ms() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64 + 1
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

/// Token + URL check without touching the gesture state, so forged messages cannot burn a real click.
fn middle_link_request_valid(token: Option<&str>, expected: &str, url: &str) -> bool {
    let Some(token) = token else { return false };
    if expected.is_empty() || !ct_eq(token.as_bytes(), expected.as_bytes()) {
        return false;
    }
    middle_link_url_ok(url)
}

/// Pure rule: a gesture timestamp exists and is within the window.
fn gesture_within(now: u64, last: u64, window: u64) -> bool {
    last != 0 && now.saturating_sub(last) <= window
}

/// Pure one-shot rule: returns the updated consumed count if an unused, recent gesture exists.
fn claim_gesture_seq(seq: u64, consumed: u64, recent: bool) -> Option<u64> {
    if recent && seq > consumed {
        Some(consumed + 1)
    } else {
        None
    }
}

/// Claims one real, recent native middle-button press on this WebView. Each press authorizes at
/// most one moon_middle_link, so a single click can never open a burst of tabs.
fn claim_middle_button_gesture(g: &TabGestures) -> bool {
    let recent = gesture_within(gesture_clock_ms(), g.middle_last_ms.get(), MIDDLE_GESTURE_WINDOW_MS);
    match claim_gesture_seq(g.middle_seq.get(), g.middle_consumed.get(), recent) {
        Some(next) => {
            g.middle_consumed.set(next);
            true
        }
        None => false,
    }
}

/// True only if a real pointer/keyboard input happened on this WebView within the autofill window.
fn autofill_user_gesture_recent(g: &TabGestures) -> bool {
    gesture_within(
        gesture_clock_ms(),
        g.last_input_ms.get(),
        AUTOFILL_GESTURE_WINDOW_MS,
    )
}

#[cfg(test)]
mod linux_parity_tests {
    use super::*;

    #[test]
    fn middle_click_token_is_per_webview_and_hardened() {
        let a = new_middle_click_token();
        let b = new_middle_click_token();
        assert_eq!(a.len(), 64);
        assert_ne!(a, b);
        let script = middle_click_script(&a);
        assert!(!script.contains("__MOON_MIDDLE_TOKEN__"));
        assert!(script.contains(&a));
        assert!(!middle_click_script(&b).contains(&a));
        assert!(script.contains("const reflectApply = Reflect.apply;"));
        assert!(script.contains(r#"'{"type":"moon_middle_link","token":"' + TOKEN + '","url":' + reflectApply(jsonStringify, null, [h]) + '}'"#));
        assert!(!script.contains("postMessage(JSON.stringify"));
    }

    #[test]
    fn middle_link_requires_exact_token_and_http_url() {
        let tok = new_middle_click_token();
        assert!(middle_link_request_valid(Some(&tok), &tok, "https://example.com/"));
        assert!(!middle_link_request_valid(None, &tok, "https://example.com/"));
        assert!(!middle_link_request_valid(Some("deadbeef"), &tok, "https://example.com/"));
        assert!(!middle_link_request_valid(Some(&tok), "", "https://example.com/"));
        assert!(!middle_link_request_valid(Some(&tok), &tok, "javascript:alert(1)"));
        assert!(!middle_link_request_valid(Some(&tok), &tok, "file:///etc/passwd"));
    }

    #[test]
    fn one_native_gesture_authorizes_at_most_one_middle_link() {
        assert_eq!(claim_gesture_seq(0, 0, true), None);
        let c = claim_gesture_seq(1, 0, true).expect("first claim");
        assert_eq!(claim_gesture_seq(1, c, true), None);
        let c2 = claim_gesture_seq(2, c, true).expect("new gesture");
        assert_eq!(claim_gesture_seq(2, c2, true), None);
        assert_eq!(claim_gesture_seq(3, c2, false), None);
    }

    #[test]
    fn autofill_needs_recent_native_input() {
        assert!(!gesture_within(10_000, 0, AUTOFILL_GESTURE_WINDOW_MS));
        assert!(gesture_within(10_000, 6_000, AUTOFILL_GESTURE_WINDOW_MS));
        assert!(!gesture_within(10_000, 4_000, AUTOFILL_GESTURE_WINDOW_MS));
        let g = TabGestures::default();
        assert!(!autofill_user_gesture_recent(&g));
        assert!(!claim_middle_button_gesture(&g));
        g.middle_seq.set(1);
        g.middle_last_ms.set(gesture_clock_ms());
        assert!(claim_middle_button_gesture(&g));
        assert!(!claim_middle_button_gesture(&g));
    }
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct MenuHoleRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    #[serde(default)]
    pub radius: f64,
}

fn apply_gdk_menu_hole(win: &gtk::gdk::Window, region: Option<&gtk::cairo::Region>) {
    win.shape_combine_region(region, 0, 0);
    if let Some(region) = region {
        win.input_shape_combine_region(region, 0, 0);
    }
    for child in win.children() {
        apply_gdk_menu_hole(&child, region);
    }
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
    let mut rects = holes;
    if rects.is_empty() && w > 0.0 && h > 0.0 {
        rects.push(MenuHoleRect { x, y, w, h, radius: 0.0 });
    }
    let _ = app.run_on_main_thread(move || {
        HOST.with(|host_cell| {
            let mut host = host_cell.borrow_mut();
            host.menu_hole_bottom = if clear || rects.is_empty() {
                0.0
            } else {
                rects.iter().map(|hole| hole.y + hole.h).fold(0.0, f64::max)
            };
            for tab in host.tabs.values() {
                let widget = tab.webview.upcast_ref::<gtk::Widget>();
                let gdk_window = widget.window();
                if clear || rects.is_empty() {
                    widget.shape_combine_region(None);
                    widget.input_shape_combine_region(None);
                    if let Some(win) = gdk_window {
                        apply_gdk_menu_hole(&win, None);
                    }
                    continue;
                }
                let alloc = widget.allocation();
                if alloc.width() <= 0 || alloc.height() <= 0 {
                    continue;
                }
                let scale = widget.scale_factor().max(1) as f64;
                let region = gtk::cairo::Region::create_rectangle(&gtk::cairo::RectangleInt::new(
                    0,
                    0,
                    alloc.width(),
                    alloc.height(),
                ));
                for hole in &rects {
                    if hole.w <= 0.0 || hole.h <= 0.0 {
                        continue;
                    }
                    let hx = (hole.x * scale).round() as i32 - alloc.x();
                    let hy = (hole.y * scale).round() as i32 - alloc.y();
                    let hw = (hole.w * scale).round() as i32;
                    let hh = (hole.h * scale).round() as i32;
                    let _ = region.subtract_rectangle(&gtk::cairo::RectangleInt::new(hx, hy, hw, hh));
                }
                widget.shape_combine_region(Some(&region));
                widget.input_shape_combine_region(Some(&region));
                if let Some(win) = gdk_window {
                    apply_gdk_menu_hole(&win, Some(&region));
                }
            }
        });
        apply_bounds_on_main_thread();
    });
}

pub fn page_menu_action(app: &AppHandle, state: Arc<SharedState>, tab_id: String, action: String, payload: String) {
    let id = if tab_id.is_empty() {
        state.active_tab_id.lock().unwrap().clone().unwrap_or_default()
    } else {
        tab_id
    };
    match action.as_str() {
        "cut" => eval_in_tab(app, id, "document.execCommand('cut')".to_string()),
        "copy" => eval_in_tab(app, id, "document.execCommand('copy')".to_string()),
        "paste" => eval_in_tab(app, id, "document.execCommand('paste')".to_string()),
        "select_all" => eval_in_tab(app, id, "document.execCommand('selectAll')".to_string()),
        "translate_selection" => {
            let tl = state.settings.lock().unwrap().translate_target_lang.clone();
            let script = crate::scripts::translate_selection_script(&tl, &payload);
            eval_in_tab(app, id, script);
        }
        "inspect" | "console" => {
            let panel_tab = if action == "console" { "console" } else { "elements" };
            let _ = app.emit(
                "devtools-open-request",
                serde_json::json!({
                    "tab_id": id,
                    "panel_tab": panel_tab,
                    "x": serde_json::Value::Null,
                    "y": serde_json::Value::Null,
                }),
            );
        }
        _ => {}
    }
}

pub fn devtools_open(
    app: &AppHandle,
    _state: Arc<SharedState>,
    tab_id: Option<String>,
    panel_tab: String,
    width_px: Option<u32>,
) {
    let w = width_px.unwrap_or(420).clamp(280, 900);
    let app_cb = app.clone();
    let _ = app.run_on_main_thread(move || {
        HOST.with(|h| {
            let mut host = h.borrow_mut();
            host.devtools_open = true;
            host.devtools_width_px = w;
        });
        apply_bounds_on_main_thread();
        let _ = app_cb.emit(
            "devtools-state",
            serde_json::json!({
                "open": true,
                "tab_id": tab_id,
                "panel_tab": panel_tab,
                "width_px": w,
            }),
        );
    });
}

pub fn devtools_close(app: &AppHandle) {
    let app_cb = app.clone();
    let _ = app.run_on_main_thread(move || {
        HOST.with(|h| {
            let mut host = h.borrow_mut();
            host.devtools_open = false;
            host.devtools_width_px = 0;
        });
        apply_bounds_on_main_thread();
        let _ = app_cb.emit(
            "devtools-state",
            serde_json::json!({
                "open": false,
                "tab_id": serde_json::Value::Null,
                "panel_tab": "elements",
                "width_px": 0,
            }),
        );
    });
}

pub fn devtools_resize(app: &AppHandle, width_px: u32) {
    let w = width_px.clamp(280, 900);
    let _ = app.run_on_main_thread(move || {
        HOST.with(|h| {
            let mut host = h.borrow_mut();
            if host.devtools_open {
                host.devtools_width_px = w;
            }
        });
        apply_bounds_on_main_thread();
    });
}

pub async fn devtools_cdp_call(
    _app: &AppHandle,
    _method: String,
    _params_json: String,
) -> Result<String, String> {
    Err("Native CDP bridge is available on Windows WebView2 builds".to_string())
}

pub fn handle_middle_click_link(app: &AppHandle, state: &Arc<SharedState>, tab_id: &str, url: &str) {
    let url = url.trim().to_string();
    if !(url.starts_with("http://") || url.starts_with("https://")) || url.len() > 8192 {
        return;
    }
    let background = state.settings.lock().unwrap().middle_click_open_in_background;
    let incog = state.is_ghost_window
        || state.tabs.lock().unwrap().iter().find(|t| t.id == tab_id).map(|t| t.incognito).unwrap_or(false);
    if background {
        let nid = state.create_tab_meta_background(url, incog);
        let _ = nid;
    } else {
        let nid = state.create_tab_meta(url.clone(), incog, false);
        activate_tab(app, state.clone(), nid);
    }
    let _ = app.emit("tabs-changed", ());
}
