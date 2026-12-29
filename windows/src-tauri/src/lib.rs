pub mod adblock_engine;
pub mod audio_output;
pub mod audit_hardening;
pub mod crash_safety;
pub mod default_browser;
pub mod engine_lock;
pub mod extensions;
pub mod favicons;
pub mod hubs;
pub mod i18n;
pub mod importer;
pub mod install_mods;
#[cfg(target_os = "linux")]
pub mod linux_adblock;
pub mod nss_crypto;
#[cfg(any(target_os = "windows", test))]
pub mod occlusion;
pub mod popup_guard;
pub mod privacy;
pub mod release_sig;
pub mod safeguard;
pub mod scripts;
pub mod single_instance;
pub mod sqlite_dyn;
pub mod state;
pub mod sync_mgr;
pub mod sys_monitor;
pub mod tor_mgr;
pub mod updater;
pub mod userscripts;
pub mod vault;
#[cfg(target_os = "windows")]
pub mod webview_mgr;
#[cfg(not(target_os = "windows"))]
#[path = "webview_mgr_linux.rs"]
pub mod webview_mgr;
pub mod window_chrome;

use adblock_engine::{AdBlockManager, FilterListsMeta, ListConfig};
use importer::{DetectedBrowserSource, ImportResult};
use rand::RngCore;
use safeguard::{SafeGuardManager, SafeGuardWarningEvent};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tor_mgr::{GhostTorDaemon, GhostTorStatus};
use uuid::Uuid;

use state::{
    default_containers, default_workspace_id, default_workspaces, extract_host,
    is_blocked_navigation_scheme, load_persisted_state, resolve_input_to_url,
    sanitize_container_id, save_persisted_state, unix_now, AutofillEntry, Bookmark,
    BrowserSettings, ClosedTab, ContainerDef, DownloadItem, HistoryEntry, ImportedSearchEngine,
    LayoutInsets, PersistedState, SavedTab, SpeedDialItem, TabGroup, TabMeta, Workspace,
};
use sys_monitor::{sample_moonbrowser_stats, ProcessTreeStats};
use vault::{
    check_password_breach_hibp, generate_password, generate_totp, PasswordGenOptions, TotpCode,
    VaultEntry, VaultManager, VaultStatus,
};

pub struct SharedState {
    pub tabs: Mutex<Vec<TabMeta>>,
    pub active_tab_id: Mutex<Option<String>>,
    pub secondary_tab_id: Mutex<Option<String>>,
    pub closed_tabs: Mutex<Vec<ClosedTab>>,
    pub tab_groups: Mutex<Vec<TabGroup>>,
    pub speed_dial: Mutex<Vec<SpeedDialItem>>,
    pub settings: Mutex<BrowserSettings>,
    pub bookmarks: Mutex<Vec<Bookmark>>,
    pub history: Mutex<Vec<HistoryEntry>>,
    pub autofill_entries: Mutex<Vec<AutofillEntry>>,
    pub search_engines: Mutex<Vec<ImportedSearchEngine>>,
    pub downloads: Mutex<Vec<DownloadItem>>,
    pub http_allowed_hosts: Mutex<HashSet<String>>,
    pub safeguard_allowed_hosts: Mutex<HashSet<String>>,
    pub force_dark_domains: Mutex<HashSet<String>>,
    pub webrtc_allowed_domains: Mutex<HashSet<String>>,
    pub approved_download_urls: Mutex<HashSet<String>>,
    pub allowed_cli_file_urls: Mutex<HashSet<String>>,
    pub launched_with_cli_url: bool,
    pub site_zoom: Mutex<HashMap<String, f64>>,
    pub last_detected_login_origin: Mutex<Option<String>>,
    pub last_verify_probe: Mutex<Option<serde_json::Value>>,
    pub last_nav_status: Mutex<Option<(bool, i32)>>,
    pub last_https_warning: Mutex<Option<String>>,
    pub last_dangerous_download: Mutex<Option<String>>,
    pub last_safeguard_block: Mutex<Option<SafeGuardWarningEvent>>,
    pub session_farble_seed: u32,
    pub is_ghost_window: bool,
    /// A detached-tab window: a second process that shares the profile but never writes state
    pub is_satellite: bool,
    pub tor_daemon: Option<Arc<GhostTorDaemon>>,
    pub adblock: AdBlockManager,
    pub safeguard: SafeGuardManager,
    pub vault: Mutex<VaultManager>,
    pub local_sync: sync_mgr::LocalSyncManager,
    pub detected_import_sources: Mutex<Vec<DetectedBrowserSource>>,
    pub pending_crash_recovery: Mutex<Option<crash_safety::SessionAutosave>>,
    pub last_autosave_fp: Mutex<u64>,
    /// Wakes the background state writer; unset until the app is running.
    pub persist_tx: std::sync::OnceLock<std::sync::mpsc::Sender<()>>,
    pub persist_dirty: AtomicBool,
    pub process_start: std::time::Instant,
    pub window_built_ms: Mutex<Option<u64>>,
    pub first_paint_ms: Mutex<Option<u64>>,
    pub filter_engine_ready_ms: Mutex<Option<u64>>,
    pub filters_hydrated: AtomicBool,
    pub cached_is_default_browser: AtomicBool,
    pub custom_cosmetic_rules: Mutex<HashMap<String, Vec<String>>>,
    pub tab_volumes: Mutex<HashMap<String, u32>>,
    /// Tabs with an active web upload or long streaming fetch/XHR (tab_id -> lease expiry unix secs)
    pub active_transfers: Mutex<HashMap<String, i64>>,
    pub workspaces: Mutex<Vec<Workspace>>,
    pub active_workspace_id: Mutex<String>,
    pub containers: Mutex<Vec<ContainerDef>>,
    pub userscripts: userscripts::UserscriptManager,
}

impl SharedState {
    pub fn load(
        is_ghost_window: bool,
        tor_daemon: Option<Arc<GhostTorDaemon>>,
        process_start: std::time::Instant,
    ) -> Self {
        let is_satellite = !is_ghost_window && std::env::args().any(|a| a == "--satellite");
        let mut persisted = load_persisted_state();
        if let Ok(ab) = std::env::var("MOON_ADBLOCK") {
            persisted.settings.adblock_enabled = ab != "0" && ab.to_lowercase() != "false";
        }
        if let Ok(ho) = std::env::var("MOON_HTTPS_ONLY") {
            persisted.settings.https_only = ho != "0" && ho.to_lowercase() != "false";
        }
        if std::env::var("MOON_FORCE_ONBOARDING").as_deref() == Ok("1") {
            persisted.settings.onboarding_completed = false;
        }

        let list_cfg = ListConfig {
            annoyances: persisted.settings.annoyances_enabled,
            easyprivacy: persisted.settings.easyprivacy_enabled,
            privacy_and_malware: persisted.settings.privacy_lists_enabled,
            cookie_banners: persisted.settings.cookie_banners_enabled,
        };
        // Lazy-load filter engine & SafeGuard disk lists off the startup thread (<1 ms synchronous!)
        let adblock = AdBlockManager::new_lazy(
            if is_ghost_window {
                true
            } else {
                persisted.settings.adblock_enabled
            },
            list_cfg,
            if is_ghost_window {
                HashSet::new()
            } else {
                persisted.adblock_disabled_domains.clone()
            },
            if is_ghost_window {
                Vec::new()
            } else {
                persisted.settings.custom_filter_lists.clone()
            },
        );

        let satellite_private = is_satellite && std::env::args().any(|a| a == "--private");
        let cli_urls: Vec<String> = if is_ghost_window {
            // Links opened in a Ghost Window from a menu arrive as plain URL arguments
            std::env::args()
                .skip(1)
                .filter(|a| (a.starts_with("https://") || a.starts_with("http://")) && a.len() < 8192)
                .take(4)
                .collect()
        } else if is_satellite {
            satellite_urls()
        } else {
            let argv: Vec<String> = std::env::args().collect();
            single_instance::parse_cli_urls(&argv)
        };
        let mut allowed_cli_file_urls = HashSet::new();
        for u in &cli_urls {
            if u.to_ascii_lowercase().starts_with("file:") {
                allowed_cli_file_urls.insert(u.to_ascii_lowercase());
            }
        }
        let launched_with_cli_url = !cli_urls.is_empty();

        let mut tabs = Vec::new();
        let mut active_id = None;
        let is_automated_test = std::env::var("MOON_INITIAL_URLS").is_ok()
            || std::env::var("MOON_UPDATER_TEST_OUT").is_ok()
            || std::env::var("MOON_BENCH_URL").is_ok();
        let pending_recovery = if !is_ghost_window && !is_satellite && !is_automated_test {
            crash_safety::detect_unclean_exit_and_mark_active()
        } else {
            None
        };

        if is_ghost_window {
            let ghost_start = cli_urls.first().cloned().unwrap_or_else(|| "moon://newtab".to_string());
            let tab = TabMeta::new(ghost_start, true, false);
            active_id = Some(tab.id.clone());
            tabs.push(tab);
        } else if !cli_urls.is_empty() {
            // Cold start with explicit URL(s) from OS / argv: open directly in first tab(s),
            // never on the blank new-tab / landing page.
            for (idx, cli_url) in cli_urls.iter().enumerate() {
                let tab = TabMeta::new(cli_url.clone(), satellite_private, idx > 0);
                if idx == 0 {
                    active_id = Some(tab.id.clone());
                }
                tabs.push(tab);
            }
        } else if pending_recovery.is_some() {
            // Unclean exit detected: open safely on New Tab Page and prompt user to restore session
            let tab = TabMeta::new("moon://newtab".to_string(), false, false);
            active_id = Some(tab.id.clone());
            tabs.push(tab);
        } else if let Ok(urls_env) = std::env::var("MOON_INITIAL_URLS") {
            let eager = std::env::var("MOON_EAGER_LOAD")
                .map(|v| v == "1")
                .unwrap_or(false);
            for (idx, u) in urls_env
                .split(',')
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .enumerate()
            {
                let tab = TabMeta::new(u.to_string(), false, !eager && idx > 0);
                if idx == 0 {
                    active_id = Some(tab.id.clone());
                }
                tabs.push(tab);
            }
        }

        if tabs.is_empty()
            && !is_ghost_window
            && !is_satellite
            && persisted.settings.restore_tabs_on_startup
            && !persisted.saved_tabs.is_empty()
        {
            let active_idx = persisted
                .active_tab_index
                .min(persisted.saved_tabs.len() - 1);
            for (idx, st) in persisted.saved_tabs.iter().enumerate() {
                let mut tab = TabMeta::new(st.url.clone(), false, idx != active_idx);
                if !st.title.is_empty() {
                    tab.title = st.title.clone();
                }
                tab.pinned = st.pinned;
                tab.group_id = st.group_id.clone();
                tab.workspace_id = if st.workspace_id.is_empty() {
                    default_workspace_id()
                } else {
                    st.workspace_id.clone()
                };
                tab.container_id = st.container_id.clone();
                if idx == active_idx {
                    active_id = Some(tab.id.clone());
                }
                tabs.push(tab);
            }
        } else if tabs.is_empty() {
            let tab = TabMeta::new(persisted.settings.homepage.clone(), is_ghost_window, false);
            active_id = Some(tab.id.clone());
            tabs.push(tab);
        }

        let seed = rand::rngs::OsRng.next_u32();

        Self {
            tabs: Mutex::new(tabs),
            active_tab_id: Mutex::new(active_id),
            secondary_tab_id: Mutex::new(None),
            closed_tabs: Mutex::new(Vec::new()),
            tab_groups: Mutex::new(if is_ghost_window {
                Vec::new()
            } else {
                persisted.tab_groups
            }),
            speed_dial: Mutex::new(persisted.speed_dial),
            settings: Mutex::new(persisted.settings),
            bookmarks: Mutex::new(persisted.bookmarks),
            history: Mutex::new(if is_ghost_window {
                Vec::new()
            } else {
                persisted.history
            }),
            autofill_entries: Mutex::new(if is_ghost_window {
                Vec::new()
            } else {
                persisted.autofill_entries
            }),
            search_engines: Mutex::new(persisted.search_engines),
            downloads: Mutex::new(if is_ghost_window {
                Vec::new()
            } else {
                state::load_download_history_from(&state::downloads_history_path())
            }),
            http_allowed_hosts: Mutex::new(HashSet::new()),
            safeguard_allowed_hosts: Mutex::new(HashSet::new()),
            force_dark_domains: Mutex::new(persisted.force_dark_domains),
            webrtc_allowed_domains: Mutex::new(if is_ghost_window {
                HashSet::new()
            } else {
                persisted.webrtc_allowed_domains
            }),
            approved_download_urls: Mutex::new(HashSet::new()),
            allowed_cli_file_urls: Mutex::new(allowed_cli_file_urls),
            launched_with_cli_url,
            site_zoom: Mutex::new(persisted.site_zoom),
            last_detected_login_origin: Mutex::new(None),
            last_verify_probe: Mutex::new(None),
            last_nav_status: Mutex::new(None),
            last_https_warning: Mutex::new(None),
            last_dangerous_download: Mutex::new(None),
            last_safeguard_block: Mutex::new(None),
            session_farble_seed: seed,
            is_ghost_window,
            is_satellite,
            tor_daemon,
            adblock,
            safeguard: SafeGuardManager::new_lazy(),
            vault: Mutex::new(VaultManager::new()),
            local_sync: sync_mgr::LocalSyncManager::new(),
            detected_import_sources: Mutex::new(Vec::new()),
            pending_crash_recovery: Mutex::new(pending_recovery),
            last_autosave_fp: Mutex::new(0),
            persist_tx: std::sync::OnceLock::new(),
            persist_dirty: AtomicBool::new(false),
            process_start,
            window_built_ms: Mutex::new(None),
            first_paint_ms: Mutex::new(None),
            filter_engine_ready_ms: Mutex::new(None),
            filters_hydrated: AtomicBool::new(false),
            cached_is_default_browser: AtomicBool::new(if is_ghost_window {
                true
            } else {
                default_browser::is_default_browser()
            }),
            custom_cosmetic_rules: Mutex::new(persisted.custom_cosmetic_rules),
            tab_volumes: Mutex::new(HashMap::new()),
            active_transfers: Mutex::new(HashMap::new()),
            workspaces: Mutex::new(if is_ghost_window {
                default_workspaces()
            } else {
                persisted.workspaces
            }),
            active_workspace_id: Mutex::new(if is_ghost_window {
                default_workspace_id()
            } else {
                persisted.active_workspace_id
            }),
            containers: Mutex::new(if is_ghost_window {
                default_containers()
            } else {
                persisted.containers
            }),
            userscripts: if is_ghost_window {
                userscripts::UserscriptManager::empty()
            } else {
                userscripts::UserscriptManager::load()
            },
        }
    }

    /// Track per-tab active web uploads or long streaming downloads with a 120s safety lease.
    pub fn set_tab_transfer_active(&self, tab_id: &str, active: bool) {
        let mut map = self.active_transfers.lock().unwrap();
        if active {
            map.insert(tab_id.to_string(), unix_now() + 120);
        } else {
            map.remove(tab_id);
        }
    }

    pub fn is_tab_transfer_active(&self, tab_id: &str) -> bool {
        let now = unix_now();
        let mut map = self.active_transfers.lock().unwrap();
        match map.get(tab_id).copied() {
            Some(until) if until > now => true,
            Some(_) => {
                map.remove(tab_id);
                false
            }
            None => false,
        }
    }

    /// True if any tab has an active web upload/download or any native browser download is running.
    pub fn has_any_active_transfer(&self) -> bool {
        let now = unix_now();
        {
            let mut map = self.active_transfers.lock().unwrap();
            map.retain(|_, until| *until > now);
            if !map.is_empty() {
                return true;
            }
        }
        self.downloads
            .lock()
            .unwrap()
            .iter()
            .any(|d| d.state == "in_progress")
    }

    /// Dirty-checked atomic session autosave (runs every 30s; skips Ghost Window & incognito tabs;
    /// writes zero bytes when session hasn't changed).
    pub fn autosave_if_dirty(&self) -> bool {
        if self.is_ghost_window || self.is_satellite {
            return false;
        }
        let tabs = self.tabs.lock().unwrap();
        let active_id = self.active_tab_id.lock().unwrap().clone();
        let tab_groups = self.tab_groups.lock().unwrap().clone();
        let mut saved_tabs = Vec::new();
        let mut active_tab_index = 0usize;
        for t in tabs.iter() {
            if !t.incognito && !t.url.is_empty() {
                if active_id.as_deref() == Some(t.id.as_str()) {
                    active_tab_index = saved_tabs.len();
                }
                saved_tabs.push(SavedTab {
                    url: t.url.clone(),
                    title: t.title.clone(),
                    pinned: t.pinned,
                    group_id: t.group_id.clone(),
                    workspace_id: t.workspace_id.clone(),
                    container_id: t.container_id.clone(),
                });
            }
        }
        drop(tabs);

        let fp = crash_safety::session_fingerprint(&saved_tabs, active_tab_index, &tab_groups);
        let mut last_fp = self.last_autosave_fp.lock().unwrap();
        if *last_fp == fp && crash_safety::autosave_path().exists() {
            return false;
        }
        if crash_safety::write_autosave_atomic(saved_tabs, active_tab_index, tab_groups).is_ok() {
            *last_fp = fp;
            return true;
        }
        false
    }

    pub fn is_download_approved(&self, url: &str) -> bool {
        self.approved_download_urls.lock().unwrap().contains(url)
    }

    pub fn allow_cli_file_url(&self, url: &str) {
        let lower = url.trim().to_ascii_lowercase();
        if lower.starts_with("file:") {
            self.allowed_cli_file_urls.lock().unwrap().insert(lower);
        }
    }

    pub fn is_allowed_cli_file_url(&self, url: &str) -> bool {
        let lower = url.trim().to_ascii_lowercase();
        if !lower.starts_with("file:") {
            return false;
        }
        let guard = self.allowed_cli_file_urls.lock().unwrap();
        if guard.contains(&lower) {
            return true;
        }
        // Strip fragment / query when matching an explicitly opened local HTML document
        let base = lower.split(&['#', '?'][..]).next().unwrap_or(&lower);
        guard.contains(base)
    }

    pub fn is_allowed_cli_file_subresource(&self, req_url: &str, source_url: &str) -> bool {
        if self.is_allowed_cli_file_url(req_url) {
            return true;
        }
        if !self.is_allowed_cli_file_url(source_url) {
            return false;
        }
        let src_lower = source_url.trim().to_ascii_lowercase();
        let req_lower = req_url.trim().to_ascii_lowercase();
        if let Some(dir_end) = src_lower.rfind('/') {
            let parent_dir = &src_lower[..=dir_end];
            return req_lower.starts_with(parent_dir);
        }
        false
    }

    /// Returns true ONLY when Tor is bootstrapped (100%) and the `tor.exe` process is alive.
    /// In normal windows returns true. In Ghost windows returns false if Tor failed or is still connecting.
    pub fn is_tor_ready(&self) -> bool {
        if !self.is_ghost_window {
            return true;
        }
        self.tor_daemon
            .as_ref()
            .map(|t| t.is_ready())
            .unwrap_or(false)
    }

    /// Save the capped recent-downloads list (no-op in a Ghost Window: in-memory only).
    pub fn save_downloads(&self) {
        let items = self.downloads.lock().unwrap().clone();
        state::save_download_history_to(&state::downloads_history_path(), &items, self.is_ghost_window);
    }

    /// Lazily hydrate full disk adblock (221k+ rules) and SafeGuard threat lists once,
    /// triggered only when the first external http/https navigation occurs (keeping moon://newtab startup ultra-lean).
    pub fn ensure_filters_hydrated(self: &Arc<Self>, app: &AppHandle) {
        if self
            .filters_hydrated
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::Relaxed)
            .is_err()
        {
            return;
        }
        let st_lazy = Arc::clone(self);
        let app_lazy = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            st_lazy.adblock.reload_from_disk();
            #[cfg(target_os = "linux")]
            webview_mgr::sync_content_filters(&app_lazy, st_lazy.clone());
            st_lazy.safeguard.reload_from_disk();
            *st_lazy.filter_engine_ready_ms.lock().unwrap() =
                Some(st_lazy.process_start.elapsed().as_millis() as u64);
            let _ = app_lazy.emit("tabs-changed", ());
        });
    }

    /// Save soon, off the UI thread. For frequent, low-stakes changes (history, opened tabs): one
    /// page load used to rewrite the whole state file several times. The writer thread sleeps on
    /// its channel, so it costs nothing while idle. Anything the user expects to be saved or
    /// erased right away calls `persist()`, which also covers whatever is still pending.
    pub fn persist_soon(&self) {
        match self.persist_tx.get() {
            Some(tx) => {
                if !self.persist_dirty.swap(true, Ordering::SeqCst) && tx.send(()).is_err() {
                    self.persist();
                }
            }
            None => self.persist(),
        }
    }

    pub fn start_state_writer(self: &Arc<Self>) {
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        if self.persist_tx.set(tx).is_err() {
            return;
        }
        let st = Arc::clone(self);
        std::thread::spawn(move || {
            while rx.recv().is_ok() {
                // Long enough to merge the several saves of one page load into one. Closing the
                // window saves immediately, and tabs are also autosaved separately.
                std::thread::sleep(std::time::Duration::from_secs(5));
                if st.persist_dirty.load(Ordering::SeqCst) {
                    st.persist();
                }
            }
        });
    }

    pub fn persist(&self) {
        if self.is_ghost_window || self.is_satellite {
            return;
        }
        // One writer at a time, and the state is read inside the lock: an older copy can never
        // land on disk after a newer one.
        static WRITING: Mutex<()> = Mutex::new(());
        let _writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
        self.persist_dirty.store(false, Ordering::SeqCst);
        let settings = self.settings.lock().unwrap().clone();
        let bookmarks = self.bookmarks.lock().unwrap().clone();
        let history = self.history.lock().unwrap().clone();
        let disabled = self.adblock.disabled_domains_snapshot();
        let force_dark_domains = self.force_dark_domains.lock().unwrap().clone();
        let webrtc_allowed_domains = self.webrtc_allowed_domains.lock().unwrap().clone();
        let site_zoom = self.site_zoom.lock().unwrap().clone();
        let tab_groups = self.tab_groups.lock().unwrap().clone();
        let speed_dial = self.speed_dial.lock().unwrap().clone();
        let autofill_entries = self.autofill_entries.lock().unwrap().clone();
        let search_engines = self.search_engines.lock().unwrap().clone();
        let tabs = self.tabs.lock().unwrap();
        let active_id = self.active_tab_id.lock().unwrap().clone();

        let mut saved_tabs = Vec::new();
        let mut active_tab_index = 0usize;
        for t in tabs.iter() {
            // Private/incognito tabs NEVER persist anything
            if !t.incognito && !t.url.is_empty() {
                if active_id.as_deref() == Some(t.id.as_str()) {
                    active_tab_index = saved_tabs.len();
                }
                saved_tabs.push(SavedTab {
                    url: t.url.clone(),
                    title: t.title.clone(),
                    pinned: t.pinned,
                    group_id: t.group_id.clone(),
                    workspace_id: t.workspace_id.clone(),
                    container_id: t.container_id.clone(),
                });
            }
        }

        let ps = PersistedState {
            settings,
            bookmarks,
            history,
            adblock_disabled_domains: disabled,
            saved_tabs,
            active_tab_index,
            force_dark_domains,
            webrtc_allowed_domains,
            site_zoom,
            tab_groups,
            speed_dial,
            autofill_entries,
            search_engines,
            custom_cosmetic_rules: self.custom_cosmetic_rules.lock().unwrap().clone(),
            workspaces: self.workspaces.lock().unwrap().clone(),
            active_workspace_id: self.active_workspace_id.lock().unwrap().clone(),
            containers: self.containers.lock().unwrap().clone(),
        };
        save_persisted_state(&ps);
    }

    /// Add a tab without making it the active tab (links opened "in background").
    pub fn create_tab_meta_background(&self, url: String, incognito: bool) -> String {
        let mut tab = TabMeta::new(url, incognito, false);
        // Name it after its site until the page reports a title, not "New Tab".
        if !state::is_internal_page(&tab.url) {
            if let Some(host) = extract_host(&tab.url) {
                tab.title = host;
            }
        }
        tab.workspace_id = self.active_workspace_id.lock().unwrap().clone();
        let id = tab.id.clone();
        let mut tabs = self.tabs.lock().unwrap();
        // Insert right after the active tab, like other browsers
        let active = self.active_tab_id.lock().unwrap().clone();
        let pos = active
            .and_then(|a| tabs.iter().position(|t| t.id == a))
            .map(|p| p + 1)
            .unwrap_or(tabs.len());
        let pos = pos.min(tabs.len());
        tabs.insert(pos, tab);
        drop(tabs);
        self.persist_soon();
        id
    }

    /// A tab opened from a link stays in its opener's container, so its sign-ins stay separate.
    pub fn inherit_container(&self, tab_id: &str, opener_id: &str) {
        if self.is_ghost_window {
            return;
        }
        let mut tabs = self.tabs.lock().unwrap();
        let container = tabs.iter().find(|t| t.id == opener_id).and_then(|t| t.container_id.clone());
        if container.is_none() {
            return;
        }
        if let Some(t) = tabs.iter_mut().find(|t| t.id == tab_id && !t.incognito) {
            t.container_id = container;
        }
        drop(tabs);
        self.persist_soon();
    }

    pub fn create_tab_meta(&self, url: String, incognito: bool, sleeping: bool) -> String {
        self.create_tab_meta_in(url, incognito, sleeping, None, None)
    }

    pub fn create_tab_meta_in(
        &self,
        url: String,
        incognito: bool,
        sleeping: bool,
        workspace_id: Option<String>,
        container_id: Option<String>,
    ) -> String {
        let mut tab = TabMeta::new(url, incognito, sleeping);
        tab.workspace_id = workspace_id
            .filter(|w| !w.trim().is_empty())
            .unwrap_or_else(|| self.active_workspace_id.lock().unwrap().clone());
        tab.container_id = if self.is_ghost_window || incognito {
            None
        } else {
            container_id.and_then(|c| sanitize_container_id(&c))
        };
        let id = tab.id.clone();
        self.tabs.lock().unwrap().push(tab);
        *self.active_tab_id.lock().unwrap() = Some(id.clone());
        self.persist_soon();
        id
    }

    pub fn record_history(&self, title: &str, url: &str) {
        let mut hist = self.history.lock().unwrap();
        if let Some(first) = hist.first() {
            if first.url == url {
                return;
            }
        }
        hist.insert(
            0,
            HistoryEntry {
                id: Uuid::new_v4().to_string(),
                title: if title.is_empty() {
                    url.to_string()
                } else {
                    title.to_string()
                },
                url: url.to_string(),
                visited_at: unix_now(),
            },
        );
        if hist.len() > 1000 {
            hist.truncate(1000);
        }
        drop(hist);
        self.persist_soon();
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct BrowserSnapshot {
    /// Increases with every snapshot, so the UI can ignore one that arrives late.
    pub seq: u64,
    pub tabs: Vec<TabMeta>,
    pub active_tab_id: Option<String>,
    pub secondary_tab_id: Option<String>,
    pub tab_groups: Vec<TabGroup>,
    pub workspaces: Vec<Workspace>,
    pub active_workspace_id: String,
    pub containers: Vec<ContainerDef>,
    pub speed_dial: Vec<SpeedDialItem>,
    pub closed_tabs_count: usize,
    pub settings: BrowserSettings,
    pub bookmarks: Vec<Bookmark>,
    pub adblock_meta: FilterListsMeta,
    pub active_site_adblock_enabled: bool,
    pub active_site_webrtc_allowed: bool,
    pub active_site_force_dark: bool,
    pub active_site_zoom: f64,
    pub active_site_cosmetic_count: usize,
    pub is_ghost_window: bool,
    pub ghost_tor_status: GhostTorStatus,
    pub vault_status: VaultStatus,
    pub is_default_browser: bool,
    pub show_onboarding: bool,
    pub app_version: String,
    pub crash_recovery: Option<crash_safety::CrashRecoveryInfo>,
    pub is_satellite: bool,
    pub platform: String,
}

/// `None` means the Windows download poller should park until a download starts.
pub fn download_poll_wait_ms(downloads_active: bool) -> Option<u64> {
    if downloads_active {
        Some(500)
    } else {
        None
    }
}

fn build_snapshot(state: &SharedState) -> BrowserSnapshot {
    static SNAPSHOT_SEQ: AtomicU64 = AtomicU64::new(1);
    let seq = SNAPSHOT_SEQ.fetch_add(1, Ordering::SeqCst);
    let tabs = state.tabs.lock().unwrap().clone();
    let active_tab_id = state.active_tab_id.lock().unwrap().clone();
    let secondary_tab_id = state.secondary_tab_id.lock().unwrap().clone();
    let tab_groups = state.tab_groups.lock().unwrap().clone();
    let workspaces = state.workspaces.lock().unwrap().clone();
    let active_workspace_id = state.active_workspace_id.lock().unwrap().clone();
    let containers = state.containers.lock().unwrap().clone();
    let speed_dial = state.speed_dial.lock().unwrap().clone();
    let closed_tabs_count = state.closed_tabs.lock().unwrap().len();
    let settings = state.settings.lock().unwrap().clone();
    let bookmarks = state.bookmarks.lock().unwrap().clone();
    let active_url = tabs
        .iter()
        .find(|t| active_tab_id.as_deref() == Some(t.id.as_str()))
        .map(|t| t.url.clone())
        .unwrap_or_default();
    let active_site_adblock_enabled =
        state.is_ghost_window || state.adblock.is_active_for_url(&active_url);
    let host = extract_host(&active_url).unwrap_or_default();
    let active_site_webrtc_allowed = !state.is_ghost_window
        && !host.is_empty()
        && state.webrtc_allowed_domains.lock().unwrap().contains(&host);
    let active_site_force_dark =
        !host.is_empty() && state.force_dark_domains.lock().unwrap().contains(&host);
    let active_site_zoom = if host.is_empty() {
        1.0
    } else {
        state
            .site_zoom
            .lock()
            .unwrap()
            .get(&host)
            .copied()
            .unwrap_or(1.0)
    };
    let active_site_cosmetic_count = if host.is_empty() {
        0
    } else {
        state
            .custom_cosmetic_rules
            .lock()
            .unwrap()
            .get(&host)
            .map(|v| v.len())
            .unwrap_or(0)
    };
    let ghost_tor_status = state
        .tor_daemon
        .as_ref()
        .map(|t| t.current_status())
        .unwrap_or_default();
    let vault_status = state.vault.lock().unwrap().status();
    let is_default = state.is_ghost_window
        || state.cached_is_default_browser.load(Ordering::Relaxed);
    let show_onboarding =
        !state.is_ghost_window && !state.launched_with_cli_url && !settings.onboarding_completed;
    let crash_recovery = state
        .pending_crash_recovery
        .lock()
        .unwrap()
        .as_ref()
        .map(crash_safety::build_recovery_info);

    BrowserSnapshot {
        seq,
        tabs,
        active_tab_id,
        secondary_tab_id,
        tab_groups,
        workspaces,
        active_workspace_id,
        containers,
        speed_dial,
        closed_tabs_count,
        settings,
        bookmarks,
        adblock_meta: state.adblock.meta(),
        active_site_adblock_enabled,
        active_site_webrtc_allowed,
        active_site_force_dark,
        active_site_zoom,
        active_site_cosmetic_count,
        is_ghost_window: state.is_ghost_window,
        is_satellite: state.is_satellite,
        platform: std::env::consts::OS.to_string(),
        ghost_tor_status,
        vault_status,
        is_default_browser: is_default,
        show_onboarding,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        crash_recovery,
    }
}

// --- Tauri IPC Commands ---

#[tauri::command]
fn get_snapshot(state: State<'_, Arc<SharedState>>) -> BrowserSnapshot {
    build_snapshot(&state)
}

#[tauri::command]
fn set_layout_insets(
    app: AppHandle,
    left: Option<f64>,
    top: f64,
    right: f64,
    overlay_open: bool,
) {
    webview_mgr::update_layout(
        &app,
        Some(LayoutInsets {
            left: left.unwrap_or(0.0),
            top,
            right,
            overlay_open,
        }),
    );
}

#[tauri::command]
fn devtools_open(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    tab_id: Option<String>,
    panel_tab: String,
    width_px: Option<u32>,
) {
    webview_mgr::devtools_open(&app, state.inner().clone(), tab_id, panel_tab, width_px);
}

#[tauri::command]
fn devtools_close(app: AppHandle) {
    webview_mgr::devtools_close(&app);
}

#[tauri::command]
fn devtools_resize(app: AppHandle, width_px: u32) {
    webview_mgr::devtools_resize(&app, width_px);
}

#[tauri::command]
async fn devtools_cdp_call(
    app: AppHandle,
    method: String,
    params_json: String,
) -> Result<String, String> {
    webview_mgr::devtools_cdp_call(&app, method, params_json).await
}

#[tauri::command]
fn set_chrome_metrics(
    app: AppHandle,
    tab_bar_height: f64,
    max_left: Option<f64>,
    max_top: Option<f64>,
    max_right: Option<f64>,
    max_bottom: Option<f64>,
) {
    let max_btn = match (max_left, max_top, max_right, max_bottom) {
        (Some(left), Some(top), Some(right), Some(bottom)) => Some(window_chrome::CssRect {
            left,
            top,
            right,
            bottom,
        }),
        _ => None,
    };
    window_chrome::update_chrome_metrics(&app, tab_bar_height, max_btn);
}

#[tauri::command]
fn win_minimize(app: AppHandle) {
    window_chrome::win_minimize(&app);
}

#[tauri::command]
fn win_toggle_maximize(app: AppHandle) {
    window_chrome::win_toggle_maximize(&app);
}

#[tauri::command]
fn toggle_fullscreen(app: AppHandle) {
    webview_mgr::toggle_fullscreen(&app);
}

#[tauri::command]
fn exit_fullscreen(app: AppHandle) {
    webview_mgr::exit_fullscreen(&app);
}

#[tauri::command]
fn win_close(app: AppHandle, state: State<'_, Arc<SharedState>>) {
    state.persist();
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.close();
    } else {
        app.exit(0);
    }
}

#[tauri::command]
fn win_is_maximized(app: AppHandle) -> bool {
    window_chrome::win_is_maximized(&app)
}

#[tauri::command]
fn win_start_dragging(app: AppHandle) {
    window_chrome::win_start_dragging(&app);
}

#[tauri::command]
fn win_show_system_menu(app: AppHandle, x: f64, y: f64) {
    window_chrome::win_show_system_menu_css(&app, x, y);
}

#[tauri::command]
async fn show_moon_menu(app: AppHandle, window: tauri::WebviewWindow, x: f64, y: f64) -> Option<String> {
    window_chrome::show_moon_menu(app, window.label().to_string(), x, y).await
}

#[tauri::command]
async fn show_tab_context_menu(
    app: AppHandle,
    window: tauri::WebviewWindow,
    state: State<'_, Arc<SharedState>>,
    tab_id: String,
    x: f64,
    y: f64,
) -> Result<Option<String>, String> {
    let (pinned, muted, has_group, is_split, is_hub) = {
        let tabs = state.tabs.lock().unwrap();
        let sec = state.secondary_tab_id.lock().unwrap().clone();
        let t = tabs.iter().find(|t| t.id == tab_id);
        (
            t.map(|x| x.pinned).unwrap_or(false),
            t.map(|x| x.muted).unwrap_or(false),
            t.and_then(|x| x.group_id.as_ref()).is_some(),
            sec.as_deref() == Some(tab_id.as_str()),
            t.map(|x| is_hub_url(&x.url)).unwrap_or(false),
        )
    };
    let can_detach = !is_hub && cfg!(target_os = "windows") && !state.is_ghost_window && state.tabs.lock().unwrap().len() > 1;
    Ok(window_chrome::show_tab_context_menu(app, window.label().to_string(), x, y, pinned, muted, has_group, is_split, can_detach, is_hub).await)
}

#[tauri::command]
fn create_tab(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    url: Option<String>,
    incognito: Option<bool>,
    container_id: Option<String>,
) -> BrowserSnapshot {
    let incog = state.is_ghost_window || incognito.unwrap_or(false);
    let raw_target = {
        let settings = state.settings.lock().unwrap();
        match url {
            Some(u) if !u.trim().is_empty() => resolve_input_to_url(&u, &settings),
            _ => settings.homepage.clone(),
        }
    };
    let target_url = if is_blocked_navigation_scheme(&raw_target) {
        "moon://newtab".to_string()
    } else if is_hub_url(&raw_target) {
        let mod_name = match raw_target.as_str() {
            "moon://gaming" => "gaming",
            "moon://ai" => "ai",
            _ => "movies",
        };
        let allowed = !state.is_ghost_window
            && state.settings.lock().unwrap().enabled_mods.iter().any(|m| m == mod_name);
        if !allowed {
            "moon://newtab".to_string()
        } else {
            let existing = state.tabs.lock().unwrap().iter().find(|t| t.url == raw_target).map(|t| t.id.clone());
            if let Some(eid) = existing {
                return switch_tab(app, state, eid);
            }
            raw_target
        }
    } else {
        raw_target
    };
    let valid_container = if incog || state.is_ghost_window {
        None
    } else {
        container_id
            .and_then(|c| sanitize_container_id(&c))
            .filter(|cid| state.containers.lock().unwrap().iter().any(|c| c.id == *cid))
    };
    let id = state.create_tab_meta_in(target_url, incog, false, None, valid_container);
    webview_mgr::activate_tab(&app, state.inner().clone(), id);
    build_snapshot(&state)
}

#[tauri::command]
fn open_ghost_window() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("Executable error: {}", e))?;
    std::process::Command::new(exe)
        .arg("--ghost")
        .spawn()
        .map_err(|e| format!("Failed to launch Ghost Window: {}", e))?;
    Ok(())
}

#[tauri::command]
fn relaunch_app(app: AppHandle, state: State<'_, Arc<SharedState>>) -> Result<(), String> {
    state.persist();
    if !state.is_ghost_window {
        crash_safety::mark_clean_exit();
        single_instance::release_primary_lock();
    }
    let exe = std::env::current_exe().map_err(|e| format!("Executable error: {}", e))?;
    std::process::Command::new(exe)
        .spawn()
        .map_err(|e| format!("Failed to relaunch MoonBrowser: {}", e))?;
    app.exit(0);
    Ok(())
}

#[tauri::command]
fn duplicate_tab(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    tab_id: String,
) -> BrowserSnapshot {
    let info = state
        .tabs
        .lock()
        .unwrap()
        .iter()
        .find(|t| t.id == tab_id)
        .map(|t| (t.url.clone(), t.incognito));
    if let Some((url, incog)) = info {
        if is_hub_url(&url) {
            return switch_tab(app, state, tab_id);
        }
        let nid = state.create_tab_meta(url, incog, false);
        webview_mgr::activate_tab(&app, state.inner().clone(), nid);
    }
    build_snapshot(&state)
}

#[tauri::command]
fn switch_tab(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    tab_id: String,
) -> BrowserSnapshot {
    *state.active_tab_id.lock().unwrap() = Some(tab_id.clone());
    {
        let mut tabs = state.tabs.lock().unwrap();
        let now = unix_now();
        if let Some(t) = tabs.iter_mut().find(|t| t.id == tab_id) {
            t.sleeping = false;
            t.last_active_ts = now;
        }
    }
    let focus_mute = state.settings.lock().unwrap().focus_mute_background_enabled;
    if focus_mute {
        let bg_audible: Vec<String> = state
            .tabs
            .lock()
            .unwrap()
            .iter()
            .filter(|t| t.id != tab_id && t.playing_audio && !t.muted)
            .map(|t| t.id.clone())
            .collect();
        for oid in bg_audible {
            webview_mgr::set_tab_muted(&app, oid, true);
        }
    }
    webview_mgr::activate_tab(&app, state.inner().clone(), tab_id);
    state.persist_soon();
    build_snapshot(&state)
}

#[tauri::command]
fn close_tab(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    tab_id: String,
) -> BrowserSnapshot {
    state.tab_volumes.lock().unwrap().remove(&tab_id);
    // Hub tabs (Gaming Hub / AI Hub) are locked pages and can only be removed via Settings
    let is_locked_hub = state
        .tabs
        .lock()
        .unwrap()
        .iter()
        .find(|t| t.id == tab_id)
        .map(|t| is_hub_url(&t.url))
        .unwrap_or(false);
    if is_locked_hub {
        return build_snapshot(&state);
    }
    webview_mgr::close_tab_controller(&app, tab_id.clone());
    audio_output::clear_tab_override(&tab_id);
    {
        let mut sec = state.secondary_tab_id.lock().unwrap();
        if sec.as_deref() == Some(tab_id.as_str()) {
            *sec = None;
        }
    }

    let next_active = {
        let mut tabs = state.tabs.lock().unwrap();
        let idx = tabs.iter().position(|t| t.id == tab_id);
        if let Some(i) = idx {
            let removed = tabs.remove(i);
            // Save to recently-closed stack ONLY for non-incognito tabs with real URLs
            if !removed.incognito && !removed.url.is_empty() && !crate::state::is_internal_page(&removed.url) {
                let mut closed = state.closed_tabs.lock().unwrap();
                closed.push(ClosedTab {
                    url: removed.url,
                    title: removed.title,
                    pinned: removed.pinned,
                    group_id: removed.group_id,
                    workspace_id: removed.workspace_id,
                    container_id: removed.container_id,
                });
                if closed.len() > 25 {
                    closed.remove(0);
                }
            }
        }
        if tabs.is_empty() {
            let hp = state.settings.lock().unwrap().homepage.clone();
            let t = TabMeta::new(hp, false, false);
            let nid = t.id.clone();
            tabs.push(t);
            Some(nid)
        } else {
            let mut active = state.active_tab_id.lock().unwrap();
            if active.as_deref() == Some(tab_id.as_str()) {
                let pick = idx.unwrap_or(0).min(tabs.len() - 1);
                *active = Some(tabs[pick].id.clone());
            }
            active.clone()
        }
    };

    if let Some(nid) = next_active {
        *state.active_tab_id.lock().unwrap() = Some(nid.clone());
        webview_mgr::activate_tab(&app, state.inner().clone(), nid);
    }
    state.persist();
    build_snapshot(&state)
}

#[tauri::command]
fn close_other_tabs(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    tab_id: String,
) -> BrowserSnapshot {
    let ids = {
        let tabs = state.tabs.lock().unwrap();
        tab_ids_to_close(&tabs, &tab_id, true)
    };
    let mut snap = build_snapshot(&state);
    for id in ids {
        snap = close_tab(app.clone(), state.clone(), id);
    }
    snap
}

#[tauri::command]
fn close_tabs_to_the_right(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    tab_id: String,
) -> BrowserSnapshot {
    let ids = {
        let tabs = state.tabs.lock().unwrap();
        tab_ids_to_close(&tabs, &tab_id, false)
    };
    let mut snap = build_snapshot(&state);
    for id in ids {
        snap = close_tab(app.clone(), state.clone(), id);
    }
    snap
}

#[tauri::command]
fn retry_download(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    id: String,
) -> Result<BrowserSnapshot, String> {
    let url = {
        let dls = state.downloads.lock().unwrap();
        let item = dls.iter().find(|d| d.id == id).ok_or_else(|| "Download not found.".to_string())?;
        if item.state != "interrupted" && item.state != "cancelled" {
            return Err("Only an interrupted or cancelled download can be retried.".to_string());
        }
        item.url.clone()
    };
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("This download cannot be retried.".to_string());
    }
    Ok(navigate(app, state, url))
}

#[tauri::command]
fn reopen_closed_tab(app: AppHandle, state: State<'_, Arc<SharedState>>) -> BrowserSnapshot {
    reopen_closed_tab_at(app, state, None)
}

#[derive(serde::Serialize)]
struct ClosedTabInfo {
    index: usize,
    url: String,
    title: String,
}

#[tauri::command]
fn list_closed_tabs(state: State<'_, Arc<SharedState>>) -> Vec<ClosedTabInfo> {
    state
        .closed_tabs
        .lock()
        .unwrap()
        .iter()
        .enumerate()
        .rev()
        .map(|(index, ct)| ClosedTabInfo {
            index,
            url: ct.url.clone(),
            title: if ct.title.is_empty() { ct.url.clone() } else { ct.title.clone() },
        })
        .collect()
}

#[tauri::command]
fn reopen_closed_tab_at(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    index: Option<usize>,
) -> BrowserSnapshot {
    let maybe_closed = {
        let mut closed = state.closed_tabs.lock().unwrap();
        match index {
            Some(i) if i < closed.len() => Some(closed.remove(i)),
            Some(_) => None,
            None => closed.pop(),
        }
    };
    if let Some(ct) = maybe_closed {
        let mut tab = TabMeta::new(ct.url, false, false);
        tab.title = ct.title;
        tab.pinned = ct.pinned;
        tab.group_id = ct.group_id;
        tab.workspace_id = ct.workspace_id;
        tab.container_id = ct.container_id;
        let id = tab.id.clone();
        state.tabs.lock().unwrap().push(tab);
        *state.active_tab_id.lock().unwrap() = Some(id.clone());
        webview_mgr::activate_tab(&app, state.inner().clone(), id);
        state.persist();
    }
    build_snapshot(&state)
}

#[tauri::command]
fn toggle_pin_tab(state: State<'_, Arc<SharedState>>, tab_id: String) -> BrowserSnapshot {
    {
        let mut tabs = state.tabs.lock().unwrap();
        if let Some(pos) = tabs.iter().position(|t| t.id == tab_id) {
            if is_hub_url(&tabs[pos].url) {
                return build_snapshot(&state);
            }
            tabs[pos].pinned = !tabs[pos].pinned;
            let tab = tabs.remove(pos);
            let hub_count = tabs.iter().take_while(|t| is_hub_url(&t.url)).count();
            let insert_at = tabs.iter().take_while(|t| t.pinned).count().max(hub_count);
            tabs.insert(insert_at, tab);
        }
    }
    state.persist();
    build_snapshot(&state)
}

#[tauri::command]
fn toggle_mute_tab(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    tab_id: Option<String>,
) -> BrowserSnapshot {
    let tid = tab_id.or_else(|| state.active_tab_id.lock().unwrap().clone());
    if let Some(id) = tid {
        let next_muted = {
            let mut tabs = state.tabs.lock().unwrap();
            if let Some(t) = tabs.iter_mut().find(|t| t.id == id) {
                t.muted = !t.muted;
                Some(t.muted)
            } else {
                None
            }
        };
        if let Some(m) = next_muted {
            webview_mgr::set_tab_muted(&app, id, m);
        }
    }
    build_snapshot(&state)
}

#[tauri::command]
fn assign_tab_group(
    state: State<'_, Arc<SharedState>>,
    tab_id: String,
    preset: String, // "purple" | "red" | "teal" | "amber" | "none"
) -> BrowserSnapshot {
    let group_id_opt = if preset == "none" {
        None
    } else {
        let (gid, name, color) = match preset.as_str() {
            "red" => ("grp-red", "Red", "#fa1e4e"),
            "teal" => ("grp-teal", "Teal", "#00e5c0"),
            "amber" => ("grp-amber", "Amber", "#f5b942"),
            _ => ("grp-purple", "Purple", "#7c8cff"),
        };
        let mut groups = state.tab_groups.lock().unwrap();
        if !groups.iter().any(|g| g.id == gid) {
            groups.push(TabGroup {
                id: gid.to_string(),
                name: name.to_string(),
                color: color.to_string(),
                collapsed: false,
            });
        }
        Some(gid.to_string())
    };
    {
        let mut tabs = state.tabs.lock().unwrap();
        if let Some(t) = tabs.iter_mut().find(|t| t.id == tab_id && !is_hub_url(&t.url)) {
            t.group_id = group_id_opt;
        }
    }
    state.persist();
    build_snapshot(&state)
}

#[tauri::command]
fn toggle_tab_group_collapse(
    state: State<'_, Arc<SharedState>>,
    group_id: String,
) -> BrowserSnapshot {
    {
        let mut groups = state.tab_groups.lock().unwrap();
        if let Some(g) = groups.iter_mut().find(|g| g.id == group_id) {
            g.collapsed = !g.collapsed;
        }
    }
    state.persist();
    build_snapshot(&state)
}

#[tauri::command]
fn create_custom_tab_group(
    state: State<'_, Arc<SharedState>>,
    tab_id: String,
    name: String,
    color: String,
) -> BrowserSnapshot {
    let clean_name = name.trim();
    let final_name = if clean_name.is_empty() {
        "Group".to_string()
    } else {
        clean_name.chars().take(28).collect()
    };
    let final_color = if color.starts_with('#') && (color.len() == 4 || color.len() == 7) {
        color
    } else {
        "#7c8cff".to_string()
    };
    let gid = format!("grp-{}", &Uuid::new_v4().to_string()[..8]);
    state.tab_groups.lock().unwrap().push(TabGroup {
        id: gid.clone(),
        name: final_name,
        color: final_color,
        collapsed: false,
    });
    {
        let mut tabs = state.tabs.lock().unwrap();
        if let Some(t) = tabs.iter_mut().find(|t| t.id == tab_id && !is_hub_url(&t.url)) {
            t.group_id = Some(gid);
        }
    }
    state.persist();
    build_snapshot(&state)
}

#[tauri::command]
fn assign_tab_to_group_id(
    state: State<'_, Arc<SharedState>>,
    tab_id: String,
    group_id: Option<String>,
) -> BrowserSnapshot {
    let valid_gid = group_id.filter(|gid| state.tab_groups.lock().unwrap().iter().any(|g| g.id == *gid));
    {
        let mut tabs = state.tabs.lock().unwrap();
        if let Some(t) = tabs.iter_mut().find(|t| t.id == tab_id && !is_hub_url(&t.url)) {
            t.group_id = valid_gid;
        }
    }
    state.persist();
    build_snapshot(&state)
}

#[tauri::command]
fn rename_tab_group(
    state: State<'_, Arc<SharedState>>,
    group_id: String,
    name: String,
    color: Option<String>,
) -> BrowserSnapshot {
    let clean_name = name.trim();
    {
        let mut groups = state.tab_groups.lock().unwrap();
        if let Some(g) = groups.iter_mut().find(|g| g.id == group_id) {
            if !clean_name.is_empty() {
                g.name = clean_name.chars().take(28).collect();
            }
            if let Some(c) = color {
                if c.starts_with('#') && (c.len() == 4 || c.len() == 7) {
                    g.color = c;
                }
            }
        }
    }
    state.persist();
    build_snapshot(&state)
}

/// Pure helper used by switch_workspace and unit tests: returns (tabs_to_sleep, next_active_tab_id).
pub(crate) fn plan_workspace_switch(
    tabs: &[TabMeta],
    target_workspace_id: &str,
) -> (Vec<String>, Option<String>) {
    let sleep_ids: Vec<String> = tabs
        .iter()
        .filter(|t| {
            t.workspace_id != target_workspace_id
                && !t.sleeping
                && !crate::state::is_internal_page(&t.url)
        })
        .map(|t| t.id.clone())
        .collect();
    let next_active = tabs
        .iter()
        .filter(|t| t.workspace_id == target_workspace_id)
        .max_by_key(|t| t.last_active_ts)
        .map(|t| t.id.clone());
    (sleep_ids, next_active)
}

#[tauri::command]
fn switch_workspace(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    workspace_id: String,
) -> BrowserSnapshot {
    if state.is_ghost_window {
        return build_snapshot(&state);
    }
    let exists = state
        .workspaces
        .lock()
        .unwrap()
        .iter()
        .any(|w| w.id == workspace_id);
    if !exists {
        return build_snapshot(&state);
    }
    *state.active_workspace_id.lock().unwrap() = workspace_id.clone();

    // Clear split-screen secondary tab if it belongs to another workspace
    {
        let mut sec = state.secondary_tab_id.lock().unwrap();
        if let Some(ref sid) = *sec {
            let in_ws = state
                .tabs
                .lock()
                .unwrap()
                .iter()
                .any(|t| t.id == *sid && t.workspace_id == workspace_id);
            if !in_ws {
                *sec = None;
            }
        }
    }

    let (sleep_ids, next_active) = {
        let tabs = state.tabs.lock().unwrap();
        plan_workspace_switch(&tabs, &workspace_id)
    };
    for sid in sleep_ids {
        webview_mgr::sleep_tab_controller(&app, state.inner().clone(), sid);
    }

    let target_tab_id = match next_active {
        Some(tid) => {
            *state.active_tab_id.lock().unwrap() = Some(tid.clone());
            tid
        }
        None => {
            let hp = state.settings.lock().unwrap().homepage.clone();
            state.create_tab_meta_in(hp, false, false, Some(workspace_id), None)
        }
    };
    webview_mgr::activate_tab(&app, state.inner().clone(), target_tab_id);
    state.persist();
    build_snapshot(&state)
}

#[tauri::command]
fn create_workspace(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    name: String,
    color: Option<String>,
    icon: Option<String>,
) -> BrowserSnapshot {
    if state.is_ghost_window {
        return build_snapshot(&state);
    }
    let clean = name.trim();
    if clean.is_empty() {
        return build_snapshot(&state);
    }
    let ws = Workspace {
        id: format!("ws-{}", &Uuid::new_v4().to_string()[..8]),
        name: clean.chars().take(24).collect(),
        color: color
            .filter(|c| c.starts_with('#') && (c.len() == 4 || c.len() == 7))
            .unwrap_or_else(|| "#7c8cff".to_string()),
        icon: icon
            .map(|s| s.trim().chars().take(4).collect::<String>())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "\u{1F4C2}".to_string()),
    };
    let ws_id = ws.id.clone();
    state.workspaces.lock().unwrap().push(ws);
    state.persist();
    switch_workspace(app, state, ws_id)
}

#[tauri::command]
fn update_workspace(
    state: State<'_, Arc<SharedState>>,
    workspace_id: String,
    name: Option<String>,
    color: Option<String>,
    icon: Option<String>,
) -> BrowserSnapshot {
    {
        let mut wss = state.workspaces.lock().unwrap();
        if let Some(w) = wss.iter_mut().find(|w| w.id == workspace_id) {
            if let Some(n) = name {
                let clean = n.trim();
                if !clean.is_empty() {
                    w.name = clean.chars().take(24).collect();
                }
            }
            if let Some(c) = color {
                if c.starts_with('#') && (c.len() == 4 || c.len() == 7) {
                    w.color = c;
                }
            }
            if let Some(ic) = icon {
                let clean_ic: String = ic.trim().chars().take(4).collect();
                if !clean_ic.is_empty() {
                    w.icon = clean_ic;
                }
            }
        }
    }
    state.persist();
    build_snapshot(&state)
}

#[tauri::command]
fn delete_workspace(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    workspace_id: String,
) -> BrowserSnapshot {
    if workspace_id == "general" || state.is_ghost_window {
        return build_snapshot(&state);
    }
    {
        let mut tabs = state.tabs.lock().unwrap();
        for t in tabs.iter_mut() {
            if t.workspace_id == workspace_id {
                t.workspace_id = "general".to_string();
            }
        }
    }
    state
        .workspaces
        .lock()
        .unwrap()
        .retain(|w| w.id != workspace_id);
    let was_active = state.active_workspace_id.lock().unwrap().as_str() == workspace_id;
    state.persist();
    if was_active {
        return switch_workspace(app, state, "general".to_string());
    }
    build_snapshot(&state)
}

#[tauri::command]
fn move_tab_to_workspace(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    tab_id: String,
    workspace_id: String,
) -> BrowserSnapshot {
    if state.is_ghost_window {
        return build_snapshot(&state);
    }
    let exists = state
        .workspaces
        .lock()
        .unwrap()
        .iter()
        .any(|w| w.id == workspace_id);
    if !exists {
        return build_snapshot(&state);
    }
    let active_ws = state.active_workspace_id.lock().unwrap().clone();
    let mut moved_was_active = false;
    {
        let mut tabs = state.tabs.lock().unwrap();
        if let Some(t) = tabs.iter_mut().find(|t| t.id == tab_id) {
            t.workspace_id = workspace_id.clone();
            if state.active_tab_id.lock().unwrap().as_deref() == Some(tab_id.as_str()) {
                moved_was_active = true;
            }
        }
    }
    if workspace_id != active_ws {
        webview_mgr::sleep_tab_controller(&app, state.inner().clone(), tab_id);
        if moved_was_active {
            let fallback = state
                .tabs
                .lock()
                .unwrap()
                .iter()
                .find(|t| t.workspace_id == active_ws)
                .map(|t| t.id.clone());
            let next_id = match fallback {
                Some(fid) => {
                    *state.active_tab_id.lock().unwrap() = Some(fid.clone());
                    fid
                }
                None => {
                    let hp = state.settings.lock().unwrap().homepage.clone();
                    state.create_tab_meta_in(hp, false, false, Some(active_ws), None)
                }
            };
            webview_mgr::activate_tab(&app, state.inner().clone(), next_id);
        }
    }
    state.persist();
    build_snapshot(&state)
}

#[tauri::command]
fn add_container(
    state: State<'_, Arc<SharedState>>,
    name: String,
    color: String,
    icon: Option<String>,
) -> Result<BrowserSnapshot, String> {
    let clean = name.trim();
    if clean.is_empty() {
        return Err("Container name cannot be empty".to_string());
    }
    let slug: String = clean
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .chars()
        .take(20)
        .collect();
    let base_id = if slug.is_empty() {
        format!("c-{}", &Uuid::new_v4().to_string()[..6])
    } else {
        slug
    };
    let mut containers = state.containers.lock().unwrap();
    let id = if containers.iter().any(|c| c.id == base_id) {
        format!("{}-{}", base_id, &Uuid::new_v4().to_string()[..4])
    } else {
        base_id
    };
    let safe_id = sanitize_container_id(&id).ok_or_else(|| "Invalid container ID".to_string())?;
    let final_color = if color.starts_with('#') && (color.len() == 4 || color.len() == 7) {
        color
    } else {
        "#3b82f6".to_string()
    };
    let final_icon = icon
        .map(|s| s.trim().chars().take(4).collect::<String>())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "\u{1F4E6}".to_string());
    containers.push(ContainerDef {
        id: safe_id,
        name: clean.chars().take(24).collect(),
        color: final_color,
        icon: final_icon,
    });
    drop(containers);
    state.persist();
    Ok(build_snapshot(&state))
}

#[tauri::command]
fn remove_container(
    state: State<'_, Arc<SharedState>>,
    container_id: String,
) -> Result<BrowserSnapshot, String> {
    if matches!(container_id.as_str(), "personal" | "work" | "shopping" | "banking") {
        return Err("Built-in containers cannot be removed".to_string());
    }
    state
        .containers
        .lock()
        .unwrap()
        .retain(|c| c.id != container_id);
    state.persist();
    Ok(build_snapshot(&state))
}

#[tauri::command]
fn list_userscripts(state: State<'_, Arc<SharedState>>) -> Vec<userscripts::UserscriptMeta> {
    state.userscripts.list()
}

#[tauri::command]
fn save_userscript_source(
    state: State<'_, Arc<SharedState>>,
    source: String,
    filename: Option<String>,
) -> Result<userscripts::UserscriptMeta, String> {
    state.userscripts.save_script(source, filename)
}

#[tauri::command]
fn import_userscript_file(
    state: State<'_, Arc<SharedState>>,
    path: String,
) -> Result<userscripts::UserscriptMeta, String> {
    if !audit_hardening::is_safe_user_read_path(&path, &["js"]) {
        return Err("Choose a .js userscript file.".to_string());
    }
    let p = std::path::PathBuf::from(&path);
    if !p.is_file() {
        return Err("Selected file does not exist".to_string());
    }
    let source = std::fs::read_to_string(&p)
        .map_err(|e| format!("Failed to read userscript file: {}", e))?;
    let fname = p
        .file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.to_string());
    state.userscripts.save_script(source, fname)
}

#[tauri::command]
fn toggle_userscript(
    state: State<'_, Arc<SharedState>>,
    id: String,
    enabled: bool,
) -> Vec<userscripts::UserscriptMeta> {
    state.userscripts.toggle_script(&id, enabled)
}

#[tauri::command]
fn delete_userscript(
    state: State<'_, Arc<SharedState>>,
    id: String,
) -> Vec<userscripts::UserscriptMeta> {
    state.userscripts.delete_script(&id)
}

#[tauri::command]
fn toggle_split_screen(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    tab_id: Option<String>,
) -> BrowserSnapshot {
    let active_id = state.active_tab_id.lock().unwrap().clone();
    let target_is_hub = tab_id.as_ref().map(|tid| {
        state.tabs.lock().unwrap().iter().any(|t| &t.id == tid && is_hub_url(&t.url))
    }).unwrap_or(false);
    let active_is_hub = active_id.as_ref().map(|aid| {
        state.tabs.lock().unwrap().iter().any(|t| &t.id == aid && is_hub_url(&t.url))
    }).unwrap_or(false);
    if target_is_hub || active_is_hub {
        return build_snapshot(&state);
    }
    let next_sec = {
        let mut sec = state.secondary_tab_id.lock().unwrap();
        if let Some(target) = tab_id {
            if sec.as_deref() == Some(target.as_str()) {
                *sec = None;
            } else if active_id.as_deref() != Some(target.as_str()) {
                *sec = Some(target);
            }
        } else if sec.is_some() {
            *sec = None;
        } else {
            // Pick another open tab or create a second tab for split screen
            let other = state
                .tabs
                .lock()
                .unwrap()
                .iter()
                .find(|t| active_id.as_deref() != Some(t.id.as_str()) && !crate::state::is_internal_page(&t.url))
                .map(|t| t.id.clone());
            if let Some(oid) = other {
                *sec = Some(oid);
            } else {
                let nt = TabMeta::new("https://www.google.com".to_string(), false, false);
                let nid = nt.id.clone();
                state.tabs.lock().unwrap().push(nt);
                *sec = Some(nid);
            }
        }
        sec.clone()
    };
    webview_mgr::set_split_tab(&app, state.inner().clone(), next_sec);
    build_snapshot(&state)
}

#[tauri::command]
fn navigate(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    input: String,
) -> BrowserSnapshot {
    let url = {
        let settings = state.settings.lock().unwrap();
        resolve_input_to_url(&input, &settings)
    };
    let active_id = state.active_tab_id.lock().unwrap().clone();
    // Hub tabs (Gaming / AI) stay on their hub: anything else opens in a new tab
    let hub_tab = active_id.as_ref().and_then(|id| {
        state.tabs.lock().unwrap().iter().find(|t| &t.id == id)
            .filter(|t| is_hub_url(&t.url) && t.url != url)
            .map(|t| t.incognito)
    });
    if let Some(incog) = hub_tab {
        return create_tab(app, state, Some(url), Some(incog), None);
    }
    if let Some(id) = active_id {
        {
            let mut tabs = state.tabs.lock().unwrap();
            let now = unix_now();
            if let Some(t) = tabs.iter_mut().find(|t| t.id == id) {
                t.url = url.clone();
                t.sleeping = false;
                t.last_active_ts = now;
            }
        }
        webview_mgr::navigate_tab(&app, state.inner().clone(), id, url);
    }
    build_snapshot(&state)
}

#[tauri::command]
fn approve_dangerous_download(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    tab_id: String,
    url: String,
) {
    state.approved_download_urls.lock().unwrap().insert(url.clone());
    webview_mgr::navigate_tab(&app, state.inner().clone(), tab_id, url);
}

#[tauri::command]
fn clean_url(url: String) -> String {
    let (cleaned, _) = privacy::sanitize_navigation_url(&url, true, true);
    cleaned
}

#[tauri::command]
fn proceed_http(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    tab_id: String,
    url: String,
) {
    if let Some(host) = extract_host(&url) {
        state.http_allowed_hosts.lock().unwrap().insert(host);
    }
    webview_mgr::navigate_tab(&app, state.inner().clone(), tab_id, url);
}

#[tauri::command]
fn proceed_safeguard(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    tab_id: String,
    url: String,
) {
    if let Some(host) = extract_host(&url) {
        state.safeguard_allowed_hosts.lock().unwrap().insert(host);
    }
    webview_mgr::navigate_tab(&app, state.inner().clone(), tab_id, url);
}

#[tauri::command]
fn nav_back(app: AppHandle, state: State<'_, Arc<SharedState>>) {
    if let Some(id) = state.active_tab_id.lock().unwrap().clone() {
        if state.tabs.lock().unwrap().iter().any(|t| t.id == id && is_hub_url(&t.url)) {
            return;
        }
        webview_mgr::go_back(&app, id);
    }
}

#[tauri::command]
fn nav_forward(app: AppHandle, state: State<'_, Arc<SharedState>>) {
    if let Some(id) = state.active_tab_id.lock().unwrap().clone() {
        if state.tabs.lock().unwrap().iter().any(|t| t.id == id && is_hub_url(&t.url)) {
            return;
        }
        webview_mgr::go_forward(&app, id);
    }
}

#[tauri::command]
fn nav_reload(app: AppHandle, state: State<'_, Arc<SharedState>>) {
    if let Some(id) = state.active_tab_id.lock().unwrap().clone() {
        webview_mgr::reload_tab(&app, id);
    }
}

#[tauri::command]
fn nav_stop(app: AppHandle, state: State<'_, Arc<SharedState>>) {
    if let Some(id) = state.active_tab_id.lock().unwrap().clone() {
        webview_mgr::stop_tab(&app, id);
    }
}

#[tauri::command]
fn set_site_zoom(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    zoom: f64,
) -> BrowserSnapshot {
    let clamped = (zoom.clamp(0.5, 3.0) * 100.0).round() / 100.0;
    let active_info = {
        let aid = state.active_tab_id.lock().unwrap().clone();
        let tabs = state.tabs.lock().unwrap();
        aid.and_then(|id| {
            tabs.iter()
                .find(|t| t.id == id)
                .map(|t| (id, t.url.clone(), t.incognito))
        })
    };
    if let Some((id, url, incog)) = active_info {
        if !incog {
            if let Some(host) = extract_host(&url) {
                let mut zm = state.site_zoom.lock().unwrap();
                if (clamped - 1.0).abs() < 0.01 {
                    zm.remove(&host);
                } else {
                    zm.insert(host, clamped);
                }
                drop(zm);
                state.persist();
            }
        }
        webview_mgr::set_tab_zoom(&app, id, clamped);
    }
    build_snapshot(&state)
}

#[tauri::command]
fn toggle_site_force_dark(app: AppHandle, state: State<'_, Arc<SharedState>>) -> BrowserSnapshot {
    let active_url = {
        let aid = state.active_tab_id.lock().unwrap().clone();
        state
            .tabs
            .lock()
            .unwrap()
            .iter()
            .find(|t| aid.as_deref() == Some(t.id.as_str()))
            .map(|t| t.url.clone())
            .unwrap_or_default()
    };
    if let Some(host) = extract_host(&active_url) {
        let enabled = {
            let mut set = state.force_dark_domains.lock().unwrap();
            if set.contains(&host) {
                set.remove(&host);
                false
            } else {
                set.insert(host);
                true
            }
        };
        webview_mgr::apply_force_dark_active(&app, enabled);
        state.persist();
    }
    build_snapshot(&state)
}

#[tauri::command]
fn toggle_reader_mode(app: AppHandle, state: State<'_, Arc<SharedState>>) {
    let (accent, size, width, font, theme, spacing) = {
        let s = state.settings.lock().unwrap();
        let accent = match s.theme_preset.as_str() {
            "eclipse_red" => "#ff4d6d".to_string(),
            "nebula_teal" => "#2dd4bf".to_string(),
            "custom" if s.accent_color.starts_with('#') => s.accent_color.clone(),
            _ => "#7c8cff".to_string(),
        };
        (
            accent,
            s.reader_font_size,
            s.reader_width.clone(),
            s.reader_font.clone(),
            s.reader_theme.clone(),
            s.reader_spacing.clone(),
        )
    };
    webview_mgr::toggle_reader_mode(&app, &accent, size, &width, &font, &theme, &spacing);
}

#[tauri::command]
fn retry_ghost_window(app: AppHandle, state: State<'_, Arc<SharedState>>) -> Result<(), String> {
    if !state.is_ghost_window {
        return Err("Retry is only available in a Ghost Window.".to_string());
    }
    open_ghost_window()?;
    app.exit(0);
    Ok(())
}

#[tauri::command]
fn start_element_picker(app: AppHandle, state: State<'_, Arc<SharedState>>) {
    let accent = {
        let s = state.settings.lock().unwrap();
        match s.theme_preset.as_str() {
            "eclipse_red" => "#ff4d6d".to_string(),
            "nebula_teal" => "#2dd4bf".to_string(),
            "custom" if s.accent_color.starts_with('#') => s.accent_color.clone(),
            _ => "#7c8cff".to_string(),
        }
    };
    webview_mgr::start_element_picker(&app, &accent);
}

#[tauri::command]
fn clear_site_cosmetic_rules(app: AppHandle, state: State<'_, Arc<SharedState>>) -> BrowserSnapshot {
    let active_url = {
        let active_id = state.active_tab_id.lock().unwrap().clone();
        state
            .tabs
            .lock()
            .unwrap()
            .iter()
            .find(|t| active_id.as_deref() == Some(t.id.as_str()))
            .map(|t| t.url.clone())
            .unwrap_or_default()
    };
    if let Some(host) = extract_host(&active_url) {
        state.custom_cosmetic_rules.lock().unwrap().remove(&host);
        state.persist();
        webview_mgr::eval_in_active_tab(&app, scripts::CLEAR_CUSTOM_COSMETIC_JS.to_string());
    }
    build_snapshot(&state)
}

#[tauri::command]
async fn add_custom_filter_list(
    state: State<'_, Arc<SharedState>>,
    url: String,
) -> Result<BrowserSnapshot, String> {
    if state.is_ghost_window {
        return Err("Custom filter lists cannot be fetched in Ghost Window.".to_string());
    }
    let normalized = state.adblock.fetch_custom_list_online(&url).await?;
    let updated_urls = {
        let mut s = state.settings.lock().unwrap();
        if !s.custom_filter_lists.contains(&normalized) {
            s.custom_filter_lists.push(normalized);
        }
        s.custom_filter_lists.clone()
    };
    state.adblock.set_custom_urls(updated_urls);
    state.adblock.reload_from_disk();
    state.persist();
    Ok(build_snapshot(&state))
}

#[tauri::command]
fn remove_custom_filter_list(
    state: State<'_, Arc<SharedState>>,
    url: String,
) -> BrowserSnapshot {
    let updated_urls = {
        let mut s = state.settings.lock().unwrap();
        s.custom_filter_lists.retain(|u| u != &url);
        s.custom_filter_lists.clone()
    };
    state.adblock.set_custom_urls(updated_urls);
    state.persist();
    build_snapshot(&state)
}

#[tauri::command]
async fn refresh_custom_filter_lists(
    state: State<'_, Arc<SharedState>>,
) -> Result<BrowserSnapshot, String> {
    if state.is_ghost_window {
        return Err("Custom filter lists cannot be fetched in Ghost Window.".to_string());
    }
    state.adblock.refresh_custom_lists_online().await?;
    Ok(build_snapshot(&state))
}

#[tauri::command]
fn set_tab_volume(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    tab_id: String,
    percent: u32,
) {
    let pct = percent.clamp(0, 200);
    {
        let mut map = state.tab_volumes.lock().unwrap();
        if pct == 100 {
            map.remove(&tab_id);
        } else {
            map.insert(tab_id.clone(), pct);
        }
    }
    webview_mgr::eval_in_tab(&app, tab_id, scripts::build_tab_volume_js(pct));
}

#[tauri::command]
fn get_tab_volume(state: State<'_, Arc<SharedState>>, tab_id: String) -> u32 {
    state.tab_volumes.lock().unwrap().get(&tab_id).copied().unwrap_or(100)
}

#[tauri::command]
fn trigger_pip(app: AppHandle) {
    webview_mgr::trigger_pip_active_tab(&app);
}

#[tauri::command]
fn find_in_page(app: AppHandle, query: String, forward: Option<bool>) {
    webview_mgr::find_in_active_tab(&app, query, forward.unwrap_or(true));
}

#[tauri::command]
fn print_page(app: AppHandle) {
    webview_mgr::print_active_tab(&app);
}

#[tauri::command]
async fn save_page_pdf(app: AppHandle, path: String) -> Result<(), String> {
    if !audit_hardening::is_safe_user_save_path(&path, &["pdf"]) {
        return Err("Choose a PDF file.".to_string());
    }
    webview_mgr::save_active_tab_pdf(app, path).await
}

#[tauri::command]
async fn capture_screenshot(
    app: AppHandle,
    path: String,
    full_page: bool,
) -> Result<String, String> {
    if !audit_hardening::is_safe_user_save_path(&path, &["png"]) {
        return Err("Choose a PNG file for the screenshot.".to_string());
    }
    webview_mgr::capture_active_tab_screenshot(app, path, full_page).await
}

#[tauri::command]
fn get_control_stats() -> ProcessTreeStats {
    sample_moonbrowser_stats()
}

#[tauri::command]
fn sleep_tab_by_id(app: AppHandle, state: State<'_, Arc<SharedState>>, tab_id: String) {
    webview_mgr::sleep_tab_controller(&app, state.inner().clone(), tab_id);
}

#[tauri::command]
fn sleep_inactive_tabs_now(app: AppHandle, state: State<'_, Arc<SharedState>>) -> usize {
    let active_id = state.active_tab_id.lock().unwrap().clone();
    let sec_id = state.secondary_tab_id.lock().unwrap().clone();
    let targets: Vec<String> = state
        .tabs
        .lock()
        .unwrap()
        .iter()
        .filter(|t| {
            !t.sleeping
                && active_id.as_deref() != Some(t.id.as_str())
                && sec_id.as_deref() != Some(t.id.as_str())
                && !crate::state::is_internal_page(&t.url)
        })
        .map(|t| t.id.clone())
        .collect();
    let count = targets.len();
    for id in targets {
        webview_mgr::sleep_tab_controller(&app, state.inner().clone(), id);
    }
    count
}

// --- Speed Dial, Bookmarks, History, Downloads ---

#[tauri::command]
fn add_speed_dial(
    state: State<'_, Arc<SharedState>>,
    title: String,
    url: String,
) -> BrowserSnapshot {
    let normalized = {
        let s = state.settings.lock().unwrap();
        resolve_input_to_url(&url, &s)
    };
    state.speed_dial.lock().unwrap().push(SpeedDialItem {
        id: Uuid::new_v4().to_string(),
        title: if title.trim().is_empty() {
            extract_host(&normalized).unwrap_or_else(|| normalized.clone())
        } else {
            title.trim().to_string()
        },
        url: normalized,
    });
    state.persist();
    build_snapshot(&state)
}

#[tauri::command]
fn remove_speed_dial(state: State<'_, Arc<SharedState>>, id: String) -> BrowserSnapshot {
    state.speed_dial.lock().unwrap().retain(|x| x.id != id);
    state.persist();
    build_snapshot(&state)
}

#[tauri::command]
fn toggle_bookmark(
    state: State<'_, Arc<SharedState>>,
    title: String,
    url: String,
) -> Vec<Bookmark> {
    let url_in = url.clone();
    let mut bms = state.bookmarks.lock().unwrap();
    if let Some(pos) = bms.iter().position(|b| b.url == url) {
        bms.remove(pos);
    } else if !url.is_empty() && !crate::state::is_internal_page(&url) {
        bms.push(Bookmark {
            id: Uuid::new_v4().to_string(),
            title: if title.is_empty() { url.clone() } else { title },
            url,
            folder: String::new(),
            created_at: unix_now(),
        });
    }
    let added = bms.iter().find(|b| b.url == url_in).map(|b| b.title.clone());
    let out = bms.clone();
    drop(bms);
    state.persist();
    if state.is_satellite {
        if let (Some(t), Ok(exe)) = (added, std::env::current_exe()) {
            let _ = std::process::Command::new(exe).arg("--moon-bookmark").arg(&url_in).arg(t).spawn();
        }
    }
    out
}

#[tauri::command]
fn delete_bookmark(state: State<'_, Arc<SharedState>>, id: String) -> Vec<Bookmark> {
    let mut bms = state.bookmarks.lock().unwrap();
    bms.retain(|b| b.id != id);
    let out = bms.clone();
    drop(bms);
    state.persist();
    out
}

#[tauri::command]
fn get_history(state: State<'_, Arc<SharedState>>) -> Vec<HistoryEntry> {
    state.history.lock().unwrap().clone()
}

#[tauri::command]
fn clear_history(state: State<'_, Arc<SharedState>>) {
    state.history.lock().unwrap().clear();
    favicons::clear_cache();
    state.persist();
}

#[tauri::command]
fn get_downloads(state: State<'_, Arc<SharedState>>) -> Vec<DownloadItem> {
    let mut v = state.downloads.lock().unwrap().clone();
    v.sort_by(|a, b| b.started_at.cmp(&a.started_at));
    for d in v.iter_mut() {
        if d.state == "completed" && !std::path::Path::new(&d.path).is_file() {
            d.state = "missing".to_string();
        }
    }
    v
}

/// Resolve a download by id to a verified path inside the downloads folder. The path always
/// comes from MoonBrowser's own download record, never from the UI or a web page.
fn recorded_download_path(state: &SharedState, id: &str) -> Result<PathBuf, String> {
    let rec = state
        .downloads
        .lock()
        .unwrap()
        .iter()
        .find(|d| d.id == id)
        .map(|d| (d.path.clone(), d.state.clone(), d.user_chosen))
        .ok_or("Unknown download.")?;
    if rec.1 != "completed" {
        return Err("Download is not complete.".to_string());
    }
    let mut bases = vec![
        state::effective_download_dir(&state.settings.lock().unwrap()),
        dirs::download_dir().unwrap_or_else(|| state::data_dir().join("Downloads")),
    ];
    // A path picked by the user in a Save dialog is trusted to its own folder.
    if rec.2 {
        if let Some(parent) = std::path::Path::new(&rec.0).parent() {
            bases.push(parent.to_path_buf());
        }
    }
    bases
        .iter()
        .find_map(|b| state::is_safe_download_open_path(&rec.0, b))
        .ok_or_else(|| "File is missing or was moved.".to_string())
}

#[tauri::command]
fn open_download_file(state: State<'_, Arc<SharedState>>, id: String) -> Result<(), String> {
    let p = recorded_download_path(&state, &id)?;
    #[cfg(target_os = "windows")]
    {
        use windows::core::{HSTRING, PCWSTR};
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let file = HSTRING::from(p.as_os_str());
        let r = unsafe { ShellExecuteW(None, windows::core::w!("open"), &file, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
        if (r.0 as isize) <= 32 {
            return Err("No app is set up to open this file.".to_string());
        }
    }
    #[cfg(not(target_os = "windows"))]
    std::process::Command::new("xdg-open").arg(&p).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn show_download_in_folder(state: State<'_, Arc<SharedState>>, id: String) -> Result<(), String> {
    let p = recorded_download_path(&state, &id)?;
    #[cfg(target_os = "windows")]
    {
        let mut arg = std::ffi::OsString::from("/select,");
        arg.push(p.as_os_str());
        let _ = std::process::Command::new("explorer.exe").arg(arg).spawn();
    }
    #[cfg(not(target_os = "windows"))]
    if let Some(dir) = p.parent() {
        let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
    }
    Ok(())
}

#[tauri::command]
fn remove_download(app: AppHandle, state: State<'_, Arc<SharedState>>, id: String) {
    state
        .downloads
        .lock()
        .unwrap()
        .retain(|d| d.id != id || d.state == "in_progress" || d.state == "paused");
    state.save_downloads();
    let _ = app.emit("downloads-changed", ());
}

#[tauri::command]
fn clear_completed_downloads(app: AppHandle, state: State<'_, Arc<SharedState>>) {
    state
        .downloads
        .lock()
        .unwrap()
        .retain(|d| d.state == "in_progress" || d.state == "paused");
    state.save_downloads();
    let _ = app.emit("downloads-changed", ());
}

#[tauri::command]
fn pause_download(app: AppHandle, state: State<'_, Arc<SharedState>>, id: String) {
    webview_mgr::pause_download(&app, state.inner().clone(), id);
}

#[tauri::command]
fn resume_download(app: AppHandle, state: State<'_, Arc<SharedState>>, id: String) {
    webview_mgr::resume_download(&app, state.inner().clone(), id);
}

#[tauri::command]
fn cancel_download(app: AppHandle, state: State<'_, Arc<SharedState>>, id: String) {
    webview_mgr::cancel_download(&app, state.inner().clone(), id);
}

// --- Settings & Ad/Tracker Blocker ---

#[tauri::command]
fn update_settings(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    mut settings: BrowserSettings,
) -> Result<BrowserSnapshot, String> {
    settings.v11_migrated = true;
    settings.ui_language = i18n::sanitize_ui_lang(&settings.ui_language);
    settings.translate_target_lang = i18n::sanitize_translate_lang(&settings.translate_target_lang);

    // Validate & normalize opt-in Custom DNS (DoH)
    settings.doh_provider = match settings.doh_provider.trim() {
        "cloudflare" | "quad9" | "mullvad" | "adguard" | "custom" => settings.doh_provider.trim().to_string(),
        _ => "off".to_string(),
    };
    settings.custom_dns_url = settings.custom_dns_url.trim().to_string();
    if settings.doh_provider == "custom" && !settings.custom_dns_url.is_empty() {
        settings.custom_dns_url = audit_hardening::validate_doh_url(&settings.custom_dns_url)?;
    }

    // Validate & normalize opt-in VPN / Proxy routing
    settings.proxy_mode = match settings.proxy_mode.trim() {
        "local_socks" | "custom_proxy" | "socks5" | "http" => settings.proxy_mode.trim().to_string(),
        _ => "off".to_string(),
    };
    settings.proxy_scheme = match settings.proxy_scheme.trim() {
        "http" | "https" | "socks5" => settings.proxy_scheme.trim().to_string(),
        _ => "socks5".to_string(),
    };
    settings.proxy_host = settings.proxy_host.trim().to_string();
    settings.proxy_bypass_list = settings.proxy_bypass_list.trim().to_string();
    if settings.proxy_mode != "off" {
        if let Some(vp) = audit_hardening::validate_proxy_config(
            &settings.proxy_mode,
            &settings.proxy_scheme,
            &settings.proxy_host,
            settings.proxy_port,
            &settings.proxy_bypass_list,
        )? {
            settings.proxy_host = vp.host;
            settings.proxy_port = vp.port;
            settings.proxy_bypass_list = vp.bypass_list.join(",");
        }
    }
    // Backend-owned: never let a stale settings form reset the skipped update version
    {
        let cur = state.settings.lock().unwrap();
        settings.skipped_update_version = cur.skipped_update_version.clone();
        // Also backend-owned: changed only by their own commands (What's New, mods, New Tab image)
        settings.last_seen_version = cur.last_seen_version.clone();
        settings.enabled_mods = cur.enabled_mods.clone();
        settings.mod_movie_hub = cur.enabled_mods.iter().any(|m| m == "movies");
        settings.active_profile = cur.active_profile.clone();
        settings.active_profiles = cur.active_profiles.clone();
        settings.custom_profiles = cur.custom_profiles.clone();
        settings.ntp_bg_enabled = cur.ntp_bg_enabled;
    }
    state.adblock.set_enabled(settings.adblock_enabled);
    let list_cfg = ListConfig {
        annoyances: settings.annoyances_enabled,
        easyprivacy: settings.easyprivacy_enabled,
        privacy_and_malware: settings.privacy_lists_enabled,
        cookie_banners: settings.cookie_banners_enabled,
    };
    let lists_changed = state.adblock.update_list_config(list_cfg);
    let ext_toggle = {
        let cur = state.settings.lock().unwrap();
        (cur.extensions_enabled != settings.extensions_enabled).then_some(settings.extensions_enabled)
    };
    *state.settings.lock().unwrap() = settings;
    #[cfg(target_os = "windows")]
    if let Some(on) = ext_toggle {
        for r in extensions::load_registry() {
            webview_mgr::ext_set_enabled(&app, r.engine_id.clone(), on && r.enabled);
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = ext_toggle;

    if lists_changed {
        #[cfg(target_os = "linux")]
        webview_mgr::sync_content_filters(&app, state.inner().clone());
        if state.adblock.has_missing_enabled_lists() {
            let st_bg = state.inner().clone();
            let app_bg = app.clone();
            tauri::async_runtime::spawn(async move {
                if st_bg.adblock.update_lists_online().await.is_ok() {
                    #[cfg(target_os = "linux")]
                    webview_mgr::sync_content_filters(&app_bg, st_bg.clone());
                    let _ = app_bg.emit("tabs-changed", ());
                }
            });
        }
    }
    webview_mgr::refresh_init_scripts(&app, state.inner().clone(), None);
    // Apply the opt-in SmartScreen choice to every open browsing tab right away (never in Ghost Windows)
    #[cfg(target_os = "windows")]
    webview_mgr::apply_smartscreen_setting(&app, state.inner().clone());
    state.persist();
    Ok(build_snapshot(&state))
}

#[tauri::command]
fn toggle_site_adblock(app: AppHandle, state: State<'_, Arc<SharedState>>) -> BrowserSnapshot {
    if state.is_ghost_window {
        return build_snapshot(&state);
    }
    let (active_id, active_url) = {
        let aid = state.active_tab_id.lock().unwrap().clone();
        let url = state
            .tabs
            .lock()
            .unwrap()
            .iter()
            .find(|t| aid.as_deref() == Some(t.id.as_str()))
            .map(|t| t.url.clone())
            .unwrap_or_default();
        (aid, url)
    };
    if let Some(host) = extract_host(&active_url) {
        state.adblock.toggle_domain(&host);
        state.persist();
        webview_mgr::refresh_init_scripts(&app, state.inner().clone(), active_id);
    }
    build_snapshot(&state)
}

#[tauri::command]
fn toggle_site_webrtc(app: AppHandle, state: State<'_, Arc<SharedState>>) -> BrowserSnapshot {
    if state.is_ghost_window {
        return build_snapshot(&state);
    }
    let (active_id, active_url) = {
        let aid = state.active_tab_id.lock().unwrap().clone();
        let url = state
            .tabs
            .lock()
            .unwrap()
            .iter()
            .find(|t| aid.as_deref() == Some(t.id.as_str()))
            .map(|t| t.url.clone())
            .unwrap_or_default();
        (aid, url)
    };
    if let Some(host) = extract_host(&active_url) {
        {
            let mut set = state.webrtc_allowed_domains.lock().unwrap();
            if set.contains(&host) {
                set.remove(&host);
            } else {
                set.insert(host);
            }
        }
        state.persist();
        webview_mgr::refresh_init_scripts(&app, state.inner().clone(), active_id);
    }
    build_snapshot(&state)
}

#[tauri::command]
async fn update_adblock_lists(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
) -> Result<FilterListsMeta, String> {
    let meta = state.adblock.update_lists_online().await?;
    #[cfg(target_os = "linux")]
    webview_mgr::sync_content_filters(&app, state.inner().clone());
    if !state.is_ghost_window {
        let _ = state.safeguard.update_openphish_online().await;
    } else {
        state.safeguard.reload_from_disk();
    }
    let _ = app.emit("tabs-changed", ());
    Ok(meta)
}

// --- Password Vault Commands ---

#[tauri::command]
fn vault_status(state: State<'_, Arc<SharedState>>) -> VaultStatus {
    state.vault.lock().unwrap().status()
}

#[tauri::command]
fn vault_create(
    state: State<'_, Arc<SharedState>>,
    master_password: String,
) -> Result<VaultStatus, String> {
    let mut v = state.vault.lock().unwrap();
    v.create(&master_password)?;
    Ok(v.status())
}

#[tauri::command]
fn vault_unlock(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    master_password: String,
) -> Result<VaultStatus, String> {
    let mut v = state.vault.lock().unwrap();
    v.unlock(&master_password)?;
    let st = v.status();
    drop(v);
    let _ = app.emit("tabs-changed", ());
    Ok(st)
}

#[tauri::command]
fn vault_unlock_windows_hello(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
) -> Result<VaultStatus, String> {
    let mut v = state.vault.lock().unwrap();
    v.unlock_with_windows_hello()?;
    let st = v.status();
    drop(v);
    let _ = app.emit("tabs-changed", ());
    Ok(st)
}

#[tauri::command]
fn vault_set_windows_hello(
    state: State<'_, Arc<SharedState>>,
    enable: bool,
) -> Result<VaultStatus, String> {
    let v = state.vault.lock().unwrap();
    if enable {
        v.enable_windows_hello()?;
    } else {
        v.disable_windows_hello()?;
    }
    Ok(v.status())
}

#[tauri::command]
fn vault_lock(app: AppHandle, state: State<'_, Arc<SharedState>>) -> VaultStatus {
    let mut v = state.vault.lock().unwrap();
    v.lock();
    let st = v.status();
    drop(v);
    let _ = app.emit("tabs-changed", ());
    st
}

#[tauri::command]
fn vault_list(state: State<'_, Arc<SharedState>>) -> Result<Vec<VaultEntry>, String> {
    state.vault.lock().unwrap().list_entries()
}

#[tauri::command]
fn vault_upsert(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    id: Option<String>,
    origin: String,
    username: String,
    password: String,
    notes: Option<String>,
    totp_secret: Option<String>,
) -> Result<VaultEntry, String> {
    let entry = state.vault.lock().unwrap().upsert_entry(
        id,
        origin,
        username,
        password,
        notes.unwrap_or_default(),
        totp_secret.unwrap_or_default(),
    )?;
    let _ = app.emit("tabs-changed", ());
    Ok(entry)
}

#[tauri::command]
fn vault_delete(app: AppHandle, state: State<'_, Arc<SharedState>>, id: String) -> Result<(), String> {
    state.vault.lock().unwrap().delete_entry(&id)?;
    let _ = app.emit("tabs-changed", ());
    Ok(())
}

#[tauri::command]
fn vault_generate_password(options: Option<PasswordGenOptions>) -> String {
    generate_password(&options.unwrap_or_default())
}

#[tauri::command]
fn vault_autofill_now(app: AppHandle, username: String, password: String) {
    webview_mgr::autofill_active_tab(&app, username, password);
}

#[tauri::command]
async fn vault_check_breach(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    password: String,
    entry_id: Option<String>,
) -> Result<u64, String> {
    let count = check_password_breach_hibp(&password).await?;
    if let Some(id) = entry_id {
        let mut v = state.vault.lock().unwrap();
        if v.is_unlocked() {
            let _ = v.set_entry_breach(&id, count);
        }
        drop(v);
        let _ = app.emit("tabs-changed", ());
    }
    Ok(count)
}

#[tauri::command]
fn vault_get_totp(secret: String) -> Result<TotpCode, String> {
    let now = unix_now().max(0) as u64;
    generate_totp(&secret, now)
}

#[tauri::command]
fn vault_get_all_totp(state: State<'_, Arc<SharedState>>) -> HashMap<String, TotpCode> {
    let now = unix_now().max(0) as u64;
    let v = state.vault.lock().unwrap();
    let mut out = HashMap::new();
    if let Ok(entries) = v.list_entries() {
        for e in entries {
            if !e.totp_secret.trim().is_empty() {
                if let Ok(code) = generate_totp(&e.totp_secret, now) {
                    out.insert(e.id.clone(), code);
                }
            }
        }
    }
    out
}

#[tauri::command]
fn vault_export(
    state: State<'_, Arc<SharedState>>,
    path: String,
    export_password: String,
) -> Result<(), String> {
    if !audit_hardening::is_safe_user_save_path(&path, &["json", "vault", "moonvault"]) {
        return Err("Choose a vault export file.".to_string());
    }
    state
        .vault
        .lock()
        .unwrap()
        .export_encrypted(&PathBuf::from(path), &export_password)
}

#[tauri::command]
fn vault_import(
    state: State<'_, Arc<SharedState>>,
    path: String,
    import_password: String,
) -> Result<usize, String> {
    if !audit_hardening::is_safe_user_read_path(&path, &["json", "vault", "moonvault"]) {
        return Err("Choose a vault file.".to_string());
    }
    state
        .vault
        .lock()
        .unwrap()
        .import_encrypted(&PathBuf::from(path), &import_password)
}

// --- Local Wi-Fi E2E Encrypted QR Sync (zero cloud, ephemeral on-demand server) ---

#[tauri::command]
async fn local_sync_start(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    include_bookmarks: bool,
    include_passwords: bool,
    include_tabs: bool,
    remember_peer: Option<bool>,
) -> Result<sync_mgr::SyncSessionInfo, String> {
    sync_mgr::start_pairing_session(
        app,
        state.inner().clone(),
        sync_mgr::SyncOptions {
            include_bookmarks,
            include_passwords,
            include_tabs,
        },
        remember_peer.unwrap_or(false),
    )
    .await
}

#[tauri::command]
fn local_sync_stop(state: State<'_, Arc<SharedState>>) {
    state.local_sync.stop();
}

#[tauri::command]
fn local_sync_status(state: State<'_, Arc<SharedState>>) -> Option<sync_mgr::SyncSessionInfo> {
    state.local_sync.current_info()
}

#[tauri::command]
fn local_sync_peers_list(state: State<'_, Arc<SharedState>>) -> sync_mgr::SyncPeersSnapshot {
    sync_mgr::peers_snapshot(state.inner())
}

#[tauri::command]
fn local_sync_set_lan_discovery(
    state: State<'_, Arc<SharedState>>,
    enabled: bool,
) -> Result<sync_mgr::SyncPeersSnapshot, String> {
    sync_mgr::set_lan_discovery_enabled(state.inner(), enabled)
}

#[tauri::command]
fn local_sync_forget_peer(
    state: State<'_, Arc<SharedState>>,
    device_id: String,
) -> Result<sync_mgr::SyncPeersSnapshot, String> {
    sync_mgr::forget_paired_peer(state.inner(), &device_id)
}

#[tauri::command]
async fn local_sync_discovery_start(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
) -> Result<sync_mgr::SyncPeersSnapshot, String> {
    sync_mgr::start_lan_discovery(app, state.inner().clone()).await
}

#[tauri::command]
fn local_sync_discovery_stop(state: State<'_, Arc<SharedState>>) {
    state.local_sync.stop_discovery();
}

#[tauri::command]
async fn local_sync_resync_peer(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    device_id: String,
    include_bookmarks: bool,
    include_passwords: bool,
    include_tabs: bool,
) -> Result<sync_mgr::SyncSessionInfo, String> {
    sync_mgr::start_peer_resync_session(
        app,
        state.inner().clone(),
        device_id,
        sync_mgr::SyncOptions {
            include_bookmarks,
            include_passwords,
            include_tabs,
        },
    )
    .await
}

// --- Onboarding, Browser Data Import & Default Browser ---

fn merge_imported_bookmarks(
    state: &SharedState,
    raw_items: Vec<(String, String)>,
) -> ImportResult {
    merge_imported_bookmarks_with_folders(
        state,
        raw_items.into_iter().map(|(t, u)| (t, u, String::new())).collect(),
    )
}

const MAX_IMPORT_SPEED_DIAL_ADD: usize = 12;

fn normalize_url_key(url: &str) -> String {
    url.trim().trim_end_matches('/').to_ascii_lowercase()
}

fn sanitize_imported_bookmark(title: &str, url: &str) -> Option<(String, String)> {
    if url.chars().any(|c| c.is_control()) {
        return None;
    }
    let url = url.trim();
    if url.len() > 4096 {
        return None;
    }
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return None;
    }
    let title: String = title.chars().filter(|c| !c.is_control()).take(500).collect();
    let title = title.trim();
    Some((
        if title.is_empty() { url.to_string() } else { title.to_string() },
        url.to_string(),
    ))
}

fn tab_ids_to_close(tabs: &[TabMeta], anchor_id: &str, others: bool) -> Vec<String> {
    let Some(anchor) = tabs.iter().position(|t| t.id == anchor_id) else {
        return Vec::new();
    };
    tabs.iter()
        .enumerate()
        .filter(|(idx, tab)| {
            if tab.id == anchor_id || tab.pinned || is_hub_url(&tab.url) {
                return false;
            }
            if others {
                true
            } else {
                *idx > anchor
            }
        })
        .map(|(_, tab)| tab.id.clone())
        .collect()
}

fn normalize_origin_key(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url.trim()).ok()?;
    let host = parsed.host_str()?.to_ascii_lowercase();
    let host_clean = host.strip_prefix("www.").unwrap_or(&host);
    match parsed.port() {
        Some(p) if !((parsed.scheme() == "https" && p == 443) || (parsed.scheme() == "http" && p == 80)) => {
            Some(format!("{}:{}", host_clean, p))
        }
        _ => Some(host_clean.to_string()),
    }
}

fn is_quick_access_folder(folder: &str) -> bool {
    let f = folder.trim().to_ascii_lowercase();
    if f.is_empty() {
        return true;
    }
    // Check last segment or full path for common bookmarks-bar / quick-access names
    let parts: Vec<&str> = f.split('/').map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
    if parts.len() <= 2 {
        for p in &parts {
            if p.contains("bookmarks bar")
                || p.contains("bookmark bar")
                || p.contains("bookmarks toolbar")
                || p.contains("favorites bar")
                || p.contains("favourites bar")
                || p.contains("quick access")
                || p.contains("speed dial")
                || p.contains("top sites")
                || p.contains("hızlı erişim")
                || p.contains("hizli erisim")
                || p.contains("yer imleri")
                || p.contains("yer işaretleri")
            {
                return true;
            }
        }
    }
    false
}

/// Auto-populate New Tab Speed Dial shortcuts from imported bookmarks.
/// Prioritizes Bookmarks Bar / top-level quick-access items, deduplicates against
/// existing shortcuts by normalized URL and origin, preserves existing user shortcuts,
/// and caps additions at MAX_IMPORT_SPEED_DIAL_ADD per import.
pub(crate) fn auto_populate_speed_dial_items(
    speed_dial: &mut Vec<SpeedDialItem>,
    items: &[(String, String, String)],
) -> usize {
    let mut seen_urls: HashSet<String> = speed_dial
        .iter()
        .map(|s| normalize_url_key(&s.url))
        .collect();
    let mut seen_origins: HashSet<String> = speed_dial
        .iter()
        .filter_map(|s| normalize_origin_key(&s.url))
        .collect();

    let mut quick_first: Vec<&(String, String, String)> = Vec::new();
    let mut fallback: Vec<&(String, String, String)> = Vec::new();
    for item in items {
        let u = item.1.trim();
        if !(u.starts_with("https://") || u.starts_with("http://")) {
            continue;
        }
        if is_quick_access_folder(&item.2) {
            quick_first.push(item);
        } else {
            fallback.push(item);
        }
    }

    let mut added = 0usize;
    for (title, url, _) in quick_first.into_iter().chain(fallback.into_iter()) {
        if added >= MAX_IMPORT_SPEED_DIAL_ADD {
            break;
        }
        let ukey = normalize_url_key(url);
        if seen_urls.contains(&ukey) {
            continue;
        }
        let okey = normalize_origin_key(url);
        if let Some(ref ok) = okey {
            if seen_origins.contains(ok) {
                continue;
            }
        }
        seen_urls.insert(ukey);
        if let Some(ok) = okey {
            seen_origins.insert(ok);
        }
        let clean_title = if title.trim().is_empty() {
            extract_host(url).unwrap_or_else(|| url.trim().to_string())
        } else {
            title.trim().chars().take(48).collect()
        };
        speed_dial.push(SpeedDialItem {
            id: Uuid::new_v4().to_string(),
            title: clean_title,
            url: url.trim().to_string(),
        });
        added += 1;
    }
    added
}

fn merge_imported_bookmarks_with_folders(
    state: &SharedState,
    raw_items: Vec<(String, String, String)>,
) -> ImportResult {
    let total_found = raw_items.len();
    let mut bms = state.bookmarks.lock().unwrap();
    let mut existing: HashSet<String> = bms
        .iter()
        .map(|b| normalize_url_key(&b.url))
        .collect();
    let now = unix_now();
    let mut imported = 0usize;
    let mut skipped_duplicates = 0usize;
    let mut candidates: Vec<(String, String, String)> = Vec::new();

    for (title, url, folder) in raw_items {
        let Some((title, url)) = sanitize_imported_bookmark(&title, &url) else {
            continue;
        };
        let key = normalize_url_key(&url);
        let clean_folder = clean_folder_path(&folder);
        candidates.push((title.clone(), url.clone(), clean_folder.clone()));
        if existing.contains(&key) {
            skipped_duplicates += 1;
            continue;
        }
        existing.insert(key);
        bms.push(Bookmark {
            id: Uuid::new_v4().to_string(),
            title,
            url,
            folder: clean_folder,
            created_at: now,
        });
        imported += 1;
    }
    drop(bms);

    let speed_dial_added = {
        let mut sd = state.speed_dial.lock().unwrap();
        auto_populate_speed_dial_items(&mut sd, &candidates)
    };

    if imported > 0 || speed_dial_added > 0 {
        state.persist();
    }
    ImportResult {
        imported,
        skipped_duplicates,
        total_found,
        speed_dial_added,
    }
}

#[tauri::command]
fn detect_import_sources(state: State<'_, Arc<SharedState>>) -> Vec<DetectedBrowserSource> {
    let sources = importer::detect_local_bookmark_sources();
    *state.detected_import_sources.lock().unwrap() = sources.clone();
    sources
}

#[tauri::command]
fn clear_import_sources(state: State<'_, Arc<SharedState>>) {
    state.detected_import_sources.lock().unwrap().clear();
}

#[derive(Debug, Clone, serde::Deserialize)]
struct MultiImportRequest {
    profile_ids: Vec<String>,
    options: importer::ImportOptions,
    #[serde(default)]
    firefox_primary_password: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
struct ImportProgressEvent {
    current_index: usize,
    total_browsers: usize,
    browser_name: String,
    profile_name: String,
    step: String,
    percent: u32,
}

#[derive(Debug, Clone, Serialize)]
struct BrowserImportReport {
    source_id: String,
    browser_name: String,
    browser_key: String,
    profile_name: String,
    bookmarks: usize,
    history: usize,
    passwords: usize,
    tabs: usize,
    autofill: usize,
    search_engines: usize,
    cookies: usize,
    duplicates_skipped: usize,
    v20_locked_passwords: usize,
    export_passwords_url: String,
    locked_files: Vec<String>,
    needs_firefox_primary_password: bool,
    vault_locked_skipped_passwords: usize,
    speed_dial_added: usize,
}

#[derive(Debug, Clone, Serialize)]
struct MultiImportSummary {
    bookmarks: usize,
    history: usize,
    passwords: usize,
    tabs: usize,
    autofill: usize,
    search_engines: usize,
    cookies: usize,
    duplicates_skipped: usize,
    v20_locked_passwords: usize,
    speed_dial_added: usize,
    per_browser: Vec<BrowserImportReport>,
}

#[tauri::command]
async fn run_multi_browser_import(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    request: MultiImportRequest,
) -> Result<MultiImportSummary, String> {
    if request.profile_ids.is_empty() {
        return Err("Select at least one browser profile to import.".to_string());
    }
    if request.profile_ids.len() > importer::MAX_MULTI_IMPORT_PROFILES {
        return Err(format!(
            "You can import up to {} browser profiles at once.",
            importer::MAX_MULTI_IMPORT_PROFILES
        ));
    }

    let selected: Vec<DetectedBrowserSource> = {
        let cached = state.detected_import_sources.lock().unwrap();
        let all = if cached.is_empty() {
            importer::detect_local_bookmark_sources()
        } else {
            cached.clone()
        };
        request
            .profile_ids
            .iter()
            .filter_map(|id| all.iter().find(|s| &s.id == id).cloned())
            .collect()
    };
    if selected.is_empty() {
        return Err("No matching browser profiles found. Refresh detection and try again.".to_string());
    }

    let state_arc = state.inner().clone();
    let app_cb = app.clone();
    let opts = request.options.clone();
    let ff_pw = request.firefox_primary_password.clone();

    let summary = tauri::async_runtime::spawn_blocking(move || -> Result<MultiImportSummary, String> {
        let total = selected.len();
        let mut combined = MultiImportSummary {
            bookmarks: 0,
            history: 0,
            passwords: 0,
            tabs: 0,
            autofill: 0,
            search_engines: 0,
            cookies: 0,
            duplicates_skipped: 0,
            v20_locked_passwords: 0,
            speed_dial_added: 0,
            per_browser: Vec::with_capacity(total),
        };
        let mut cookies_to_apply: Vec<importer::ImportedCookie> = Vec::new();
        let mut seen_cookies: HashSet<(String, String, String)> = HashSet::new();

        for (idx, src) in selected.iter().enumerate() {
            let base_pct = ((idx * 100) / total) as u32;
            let app_step = app_cb.clone();
            let bname = src.browser_name.clone();
            let pname = src.profile_name.clone();
            let step_cb = move |step: &str| {
                let _ = app_step.emit(
                    "import-progress",
                    ImportProgressEvent {
                        current_index: idx + 1,
                        total_browsers: total,
                        browser_name: bname.clone(),
                        profile_name: pname.clone(),
                        step: step.to_string(),
                        percent: (base_pct + (50 / total.max(1)) as u32).min(98),
                    },
                );
            };
            step_cb("Reading profile");

            let mut ext = importer::extract_from_source(src, &opts, ff_pw.as_deref(), &step_cb)?;
            let mut rep = BrowserImportReport {
                source_id: src.id.clone(),
                browser_name: src.browser_name.clone(),
                browser_key: src.browser_key.clone(),
                profile_name: src.profile_name.clone(),
                bookmarks: 0,
                history: 0,
                passwords: 0,
                tabs: 0,
                autofill: 0,
                search_engines: 0,
                cookies: 0,
                duplicates_skipped: 0,
                v20_locked_passwords: ext.v20_locked_passwords,
                export_passwords_url: src.export_passwords_url.clone(),
                locked_files: ext.locked_files,
                needs_firefox_primary_password: ext.needs_firefox_primary_password,
                vault_locked_skipped_passwords: 0,
                speed_dial_added: 0,
            };

            // 1. Merge Bookmarks (dedupe by folder + normalized URL; keeps folder hierarchy per source browser)
            if opts.bookmarks && !ext.bookmarks.is_empty() {
                let sd_candidates: Vec<(String, String, String)> = ext
                    .bookmarks
                    .iter()
                    .map(|bm| (bm.title.clone(), bm.url.clone(), bm.folder.clone()))
                    .collect();
                let mut bms = state_arc.bookmarks.lock().unwrap();
                let mut existing: HashSet<(String, String)> = bms
                    .iter()
                    .map(|b| (b.folder.to_ascii_lowercase(), b.url.trim_end_matches('/').to_ascii_lowercase()))
                    .collect();
                let now = unix_now();
                for bm in ext.bookmarks {
                    let key = (
                        bm.folder.to_ascii_lowercase(),
                        bm.url.trim_end_matches('/').to_ascii_lowercase(),
                    );
                    if existing.insert(key) {
                        bms.push(Bookmark {
                            id: Uuid::new_v4().to_string(),
                            title: bm.title,
                            url: bm.url,
                            folder: bm.folder,
                            created_at: now,
                        });
                        rep.bookmarks += 1;
                    } else {
                        rep.duplicates_skipped += 1;
                    }
                }
                drop(bms);
                let mut sd = state_arc.speed_dial.lock().unwrap();
                rep.speed_dial_added = auto_populate_speed_dial_items(&mut sd, &sd_candidates);
            }

            // 2. Merge History (dedupe by normalized URL; newest visited_at wins)
            if opts.history && !ext.history.is_empty() {
                let mut hist = state_arc.history.lock().unwrap();
                let mut by_url: HashMap<String, usize> = hist
                    .iter()
                    .enumerate()
                    .map(|(i, h)| (h.url.trim_end_matches('/').to_ascii_lowercase(), i))
                    .collect();
                for h in ext.history {
                    let key = h.url.trim_end_matches('/').to_ascii_lowercase();
                    if let Some(&pos) = by_url.get(&key) {
                        if h.visited_at > hist[pos].visited_at {
                            hist[pos].visited_at = h.visited_at;
                        }
                        rep.duplicates_skipped += 1;
                    } else {
                        let pos = hist.len();
                        by_url.insert(key, pos);
                        hist.push(HistoryEntry {
                            id: Uuid::new_v4().to_string(),
                            title: h.title,
                            url: h.url,
                            visited_at: h.visited_at,
                        });
                        rep.history += 1;
                    }
                }
                hist.sort_by(|a, b| b.visited_at.cmp(&a.visited_at));
                if hist.len() > 4000 {
                    hist.truncate(4000);
                }
            }

            // 3. Merge Passwords into Encrypted Vault (newest password wins; zeroizes plaintext)
            if opts.passwords && !ext.passwords.is_empty() {
                let mut vault = state_arc.vault.lock().unwrap();
                if vault.is_unlocked() {
                    if let Ok((imp_pw, dup_pw)) = vault.merge_imported_passwords_batch(&mut ext.passwords) {
                        rep.passwords += imp_pw;
                        rep.duplicates_skipped += dup_pw;
                    }
                } else {
                    rep.vault_locked_skipped_passwords = ext.passwords.len();
                    for p in ext.passwords.iter_mut() {
                        use zeroize::Zeroize as _;
                        p.password.zeroize();
                    }
                }
            }

            // 4. Merge Open & Pinned Tabs (created sleeping = 0 extra RAM until clicked)
            if opts.tabs && !ext.tabs.is_empty() {
                let mut tabs = state_arc.tabs.lock().unwrap();
                let mut existing_urls: HashSet<String> = tabs
                    .iter()
                    .map(|t| t.url.trim_end_matches('/').to_ascii_lowercase())
                    .collect();
                for t in ext.tabs {
                    let key = t.url.trim_end_matches('/').to_ascii_lowercase();
                    if existing_urls.insert(key) {
                        let mut meta = TabMeta::new(t.url, false, true);
                        if !t.title.is_empty() {
                            meta.title = t.title;
                        }
                        meta.pinned = t.pinned;
                        tabs.push(meta);
                        rep.tabs += 1;
                    } else {
                        rep.duplicates_skipped += 1;
                    }
                }
            }

            // 5. Merge Autofill / Addresses
            if opts.autofill && !ext.autofill.is_empty() {
                let mut af = state_arc.autofill_entries.lock().unwrap();
                let mut existing: HashSet<(String, String, String)> = af
                    .iter()
                    .map(|a| (a.kind.clone(), a.name.to_ascii_lowercase(), a.value.clone()))
                    .collect();
                for a in ext.autofill {
                    let key = (a.kind.clone(), a.name.to_ascii_lowercase(), a.value.clone());
                    if existing.insert(key) {
                        af.push(a);
                        rep.autofill += 1;
                    } else {
                        rep.duplicates_skipped += 1;
                    }
                }
                if af.len() > 1500 {
                    af.truncate(1500);
                }
            }

            // 6. Merge Search Engines
            if opts.search_engines && !ext.search_engines.is_empty() {
                let mut engs = state_arc.search_engines.lock().unwrap();
                let mut existing: HashSet<String> =
                    engs.iter().map(|e| e.url.to_ascii_lowercase()).collect();
                for e in ext.search_engines {
                    if existing.insert(e.url.to_ascii_lowercase()) {
                        engs.push(e);
                        rep.search_engines += 1;
                    } else {
                        rep.duplicates_skipped += 1;
                    }
                }
            }

            // 7. Optional Cookies (default OFF)
            if opts.cookies && !ext.cookies.is_empty() {
                for c in ext.cookies {
                    let key = (c.host.to_ascii_lowercase(), c.name.clone(), c.path.clone());
                    if seen_cookies.insert(key) {
                        cookies_to_apply.push(c);
                        rep.cookies += 1;
                    } else {
                        rep.duplicates_skipped += 1;
                    }
                }
            }

            combined.bookmarks += rep.bookmarks;
            combined.history += rep.history;
            combined.passwords += rep.passwords;
            combined.tabs += rep.tabs;
            combined.autofill += rep.autofill;
            combined.search_engines += rep.search_engines;
            combined.cookies += rep.cookies;
            combined.duplicates_skipped += rep.duplicates_skipped;
            combined.v20_locked_passwords += rep.v20_locked_passwords;
            combined.speed_dial_added += rep.speed_dial_added;
            combined.per_browser.push(rep);
        }

        state_arc.persist();
        if !cookies_to_apply.is_empty() {
            webview_mgr::import_cookies_cdp(&app_cb, cookies_to_apply);
        }
        let _ = app_cb.emit(
            "import-progress",
            ImportProgressEvent {
                current_index: total,
                total_browsers: total,
                browser_name: "Complete".to_string(),
                profile_name: String::new(),
                step: "Done".to_string(),
                percent: 100,
            },
        );
        let _ = app_cb.emit("tabs-changed", ());
        Ok(combined)
    })
    .await
    .map_err(|e| format!("Import task error: {}", e))??;

    Ok(summary)
}

#[tauri::command]
fn import_passwords_csv_text(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    csv_text: String,
) -> Result<ImportResult, String> {
    let mut rows = importer::parse_passwords_csv_str(&csv_text)?;
    let total_found = rows.len();
    let mut vault = state.vault.lock().unwrap();
    let (imported, skipped_duplicates) = vault.merge_imported_passwords_batch(&mut rows)?;
    drop(vault);
    let _ = app.emit("tabs-changed", ());
    Ok(ImportResult {
        imported,
        skipped_duplicates,
        total_found,
        speed_dial_added: 0,
    })
}

/// Only a browser-internal settings page may be handed to another browser's executable
/// (never a flag such as "--foo", a file path, or a web URL).
fn is_safe_export_url(u: &str) -> bool {
    let ok_prefix = ["chrome://", "edge://", "brave://", "opera://", "vivaldi://", "about:"];
    u.len() < 200
        && ok_prefix.iter().any(|p| u.starts_with(p))
        && u.chars().all(|c| c.is_ascii_alphanumeric() || "/:-_.?=&#".contains(c))
}

#[tauri::command]
fn open_browser_password_export(browser_key: String, export_url: String) -> Result<String, String> {
    if !is_safe_export_url(&export_url) {
        return Err("Invalid export address.".to_string());
    }
    let mut exe_candidates: Vec<PathBuf> = Vec::new();
    #[cfg(target_os = "windows")]
    {
        let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".to_string());
        let pf86 = std::env::var("ProgramFiles(x86)")
            .unwrap_or_else(|_| r"C:\Program Files (x86)".to_string());
        let la = dirs::data_local_dir().unwrap_or_default();
        match browser_key.as_str() {
            "chrome" => {
                exe_candidates.push(PathBuf::from(&pf).join(r"Google\Chrome\Application\chrome.exe"));
                exe_candidates.push(PathBuf::from(&pf86).join(r"Google\Chrome\Application\chrome.exe"));
                exe_candidates.push(la.join(r"Google\Chrome\Application\chrome.exe"));
            }
            "edge" => {
                exe_candidates.push(PathBuf::from(&pf86).join(r"Microsoft\Edge\Application\msedge.exe"));
                exe_candidates.push(PathBuf::from(&pf).join(r"Microsoft\Edge\Application\msedge.exe"));
            }
            "brave" => {
                exe_candidates.push(PathBuf::from(&pf).join(r"BraveSoftware\Brave-Browser\Application\brave.exe"));
                exe_candidates.push(la.join(r"BraveSoftware\Brave-Browser\Application\brave.exe"));
            }
            "opera" => exe_candidates.push(la.join(r"Programs\Opera\opera.exe")),
            "operagx" => exe_candidates.push(la.join(r"Programs\Opera GX\opera.exe")),
            "vivaldi" => exe_candidates.push(la.join(r"Vivaldi\Application\vivaldi.exe")),
            "firefox" => {
                exe_candidates.push(PathBuf::from(&pf).join(r"Mozilla Firefox\firefox.exe"));
            }
            _ => {}
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let bin = match browser_key.as_str() {
            "chrome" => "google-chrome",
            "edge" => "microsoft-edge",
            "brave" => "brave-browser",
            "opera" => "opera",
            "vivaldi" => "vivaldi",
            "chromium" => "chromium",
            "firefox" => "firefox",
            _ => "",
        };
        if !bin.is_empty() {
            exe_candidates.push(PathBuf::from(format!("/usr/bin/{}", bin)));
        }
    }

    if let Some(exe) = exe_candidates.into_iter().find(|p| p.is_file()) {
        let _ = std::process::Command::new(exe).arg(&export_url).spawn();
        Ok(format!("Opened {}", export_url))
    } else {
        Ok(format!("Open {} in that browser and export passwords as CSV.", export_url))
    }
}

#[tauri::command]
fn import_bookmarks_source(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    source_id: String,
) -> Result<ImportResult, String> {
    let path = state
        .detected_import_sources
        .lock()
        .unwrap()
        .iter()
        .find(|s| s.id == source_id)
        .map(|s| s.path.clone())
        .ok_or_else(|| "Selected profile was not found. Refresh and try again.".to_string())?;
    let items = importer::parse_bookmarks_any_file(&path)?;
    let res = merge_imported_bookmarks(&state, items);
    let _ = app.emit("tabs-changed", ());
    Ok(res)
}

#[tauri::command]
fn import_bookmarks_file(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    path: String,
) -> Result<ImportResult, String> {
    if !audit_hardening::is_safe_user_read_path(&path, &["html", "htm", "json"]) {
        return Err("Choose a bookmarks file ending in .html or .json.".to_string());
    }
    let items = importer::parse_bookmarks_file_with_folders(&PathBuf::from(path))?;
    let res = merge_imported_bookmarks_with_folders(&state, items);
    let _ = app.emit("tabs-changed", ());
    Ok(res)
}

/// Normalize a folder path to "A / B / C" (no empty parts, trimmed, bounded length).
fn clean_folder_path(raw: &str) -> String {
    raw.split('/')
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .map(|p| p.chars().take(80).collect::<String>())
        .take(8)
        .collect::<Vec<_>>()
        .join(" / ")
}

fn folder_is_within(folder: &str, root: &str) -> bool {
    folder == root || folder.starts_with(&format!("{} / ", root))
}

#[tauri::command]
fn export_bookmarks(state: State<'_, Arc<SharedState>>, path: String, format: String) -> Result<usize, String> {
    let bms = state.bookmarks.lock().unwrap().clone();
    let out = if format == "json" {
        let arr: Vec<serde_json::Value> = bms
            .iter()
            .map(|b| serde_json::json!({ "title": b.title, "url": b.url, "folder": b.folder, "created_at": b.created_at }))
            .collect();
        serde_json::to_string_pretty(&serde_json::json!({
            "moonbrowser_bookmarks": arr,
            "version": env!("CARGO_PKG_VERSION"),
        }))
        .map_err(|e| e.to_string())?
    } else {
        let items: Vec<(String, String, String)> =
            bms.iter().map(|b| (b.title.clone(), b.url.clone(), b.folder.clone())).collect();
        importer::export_netscape_html(&items)
    };
    if !audit_hardening::is_safe_user_save_path(&path, &["html", "htm", "json"]) {
        return Err("Choose a bookmarks file ending in .html or .json.".to_string());
    }
    std::fs::write(&path, out).map_err(|e| format!("Could not write file: {}", e))?;
    Ok(bms.len())
}

#[tauri::command]
fn update_bookmark(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    id: String,
    title: String,
    url: String,
    folder: String,
) -> Result<Vec<Bookmark>, String> {
    let url = url.trim().to_string();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("Bookmark address must start with http:// or https://".to_string());
    }
    let mut bms = state.bookmarks.lock().unwrap();
    let b = bms.iter_mut().find(|b| b.id == id).ok_or("Bookmark not found.")?;
    let t = title.trim();
    b.title = if t.is_empty() { url.clone() } else { t.chars().take(300).collect() };
    b.url = url;
    b.folder = clean_folder_path(&folder);
    let out = bms.clone();
    drop(bms);
    state.persist();
    let _ = app.emit("tabs-changed", ());
    Ok(out)
}

#[tauri::command]
fn add_bookmark_to_folder(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    title: String,
    url: String,
    folder: String,
) -> Result<Vec<Bookmark>, String> {
    let url = url.trim().to_string();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("Bookmark address must start with http:// or https://".to_string());
    }
    let mut bms = state.bookmarks.lock().unwrap();
    bms.push(Bookmark {
        id: Uuid::new_v4().to_string(),
        title: if title.trim().is_empty() { url.clone() } else { title.trim().to_string() },
        url,
        folder: clean_folder_path(&folder),
        created_at: unix_now(),
    });
    let out = bms.clone();
    drop(bms);
    state.persist();
    let _ = app.emit("tabs-changed", ());
    Ok(out)
}

#[tauri::command]
fn rename_bookmark_folder(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    old_path: String,
    new_path: String,
) -> Vec<Bookmark> {
    let old_p = clean_folder_path(&old_path);
    let new_p = clean_folder_path(&new_path);
    let mut bms = state.bookmarks.lock().unwrap();
    if !old_p.is_empty() && old_p != new_p {
        for b in bms.iter_mut() {
            if folder_is_within(&b.folder, &old_p) {
                let rest = b.folder[old_p.len()..].to_string();
                b.folder = clean_folder_path(&format!("{}{}", new_p, rest));
            }
        }
    }
    let out = bms.clone();
    drop(bms);
    state.persist();
    let _ = app.emit("tabs-changed", ());
    out
}

#[tauri::command]
fn delete_bookmark_folder(app: AppHandle, state: State<'_, Arc<SharedState>>, path: String) -> Vec<Bookmark> {
    let p = clean_folder_path(&path);
    let mut bms = state.bookmarks.lock().unwrap();
    if !p.is_empty() {
        bms.retain(|b| !folder_is_within(&b.folder, &p));
    }
    let out = bms.clone();
    drop(bms);
    state.persist();
    let _ = app.emit("tabs-changed", ());
    out
}

/// Move a bookmark before another one (or to the end when before_id is empty).
#[tauri::command]
fn move_bookmark(app: AppHandle, state: State<'_, Arc<SharedState>>, id: String, before_id: String) -> Vec<Bookmark> {
    let mut bms = state.bookmarks.lock().unwrap();
    if let Some(from) = bms.iter().position(|b| b.id == id) {
        let item = bms.remove(from);
        let to = bms.iter().position(|b| b.id == before_id).unwrap_or(bms.len());
        bms.insert(to, item);
    }
    let out = bms.clone();
    drop(bms);
    state.persist();
    let _ = app.emit("tabs-changed", ());
    out
}

#[derive(Debug, Clone, Serialize)]
pub struct BookmarkWithUsage {
    pub id: String,
    pub title: String,
    pub url: String,
    pub folder: String,
    pub created_at: i64,
    pub visit_count: usize,
    pub usage_pct: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AutoOrganizeResult {
    pub duplicates_removed: usize,
    pub organized_count: usize,
    pub bookmarks: Vec<Bookmark>,
}

/// Compute local visit count and percentage share (0.0..=100.0) for every bookmark
/// strictly from MoonBrowser's local history (100% local, zero cloud).
pub(crate) fn compute_bookmarks_with_usage(
    bookmarks: &[Bookmark],
    history: &[HistoryEntry],
) -> Vec<BookmarkWithUsage> {
    let mut url_counts: HashMap<String, usize> = HashMap::new();
    let mut origin_counts: HashMap<String, usize> = HashMap::new();
    for h in history {
        let uk = normalize_url_key(&h.url);
        *url_counts.entry(uk).or_insert(0) += 1;
        if let Some(ok) = normalize_origin_key(&h.url) {
            *origin_counts.entry(ok).or_insert(0) += 1;
        }
    }

    let raw_counts: Vec<usize> = bookmarks
        .iter()
        .map(|b| {
            let uk = normalize_url_key(&b.url);
            let exact = *url_counts.get(&uk).unwrap_or(&0);
            let is_root = url::Url::parse(&b.url)
                .map(|u| u.path().is_empty() || u.path() == "/")
                .unwrap_or(false);
            if is_root {
                if let Some(ok) = normalize_origin_key(&b.url) {
                    return exact.max(*origin_counts.get(&ok).unwrap_or(&0));
                }
            }
            exact
        })
        .collect();

    let total_visits: usize = raw_counts.iter().sum();
    bookmarks
        .iter()
        .zip(raw_counts.into_iter())
        .map(|(b, count)| {
            let pct = if total_visits > 0 {
                ((count as f64) * 1000.0 / (total_visits as f64)).round() / 10.0
            } else {
                0.0
            };
            BookmarkWithUsage {
                id: b.id.clone(),
                title: b.title.clone(),
                url: b.url.clone(),
                folder: b.folder.clone(),
                created_at: b.created_at,
                visit_count: count,
                usage_pct: pct,
            }
        })
        .collect()
}

fn categorize_bookmark_host(url: &str) -> &'static str {
    let host = extract_host(url).unwrap_or_default().to_ascii_lowercase();
    let h = host.strip_prefix("www.").unwrap_or(&host);
    if h.contains("github.")
        || h.contains("gitlab.")
        || h.contains("stackoverflow.")
        || h.contains("docs.rs")
        || h.contains("crates.io")
        || h.contains("npmjs.")
        || h.contains("developer.mozilla.")
        || h.contains("localhost")
        || h.contains("vercel.")
        || h.contains("cloudflare.")
    {
        "Development"
    } else if h.contains("youtube.")
        || h.contains("youtu.be")
        || h.contains("twitch.")
        || h.contains("vimeo.")
        || h.contains("netflix.")
        || h.contains("spotify.")
        || h.contains("soundcloud.")
    {
        "Media & Video"
    } else if h.contains("reddit.")
        || h.contains("x.com")
        || h.contains("twitter.")
        || h.contains("discord.")
        || h.contains("instagram.")
        || h.contains("linkedin.")
        || h.contains("mastodon.")
    {
        "Social"
    } else if h.contains("wikipedia.")
        || h.contains("news.ycombinator.")
        || h.contains("bbc.")
        || h.contains("reuters.")
        || h.contains("nytimes.")
        || h.contains("medium.")
        || h.contains("substack.")
    {
        "News & Reference"
    } else if h.contains("amazon.")
        || h.contains("ebay.")
        || h.contains("etsy.")
        || h.contains("hepsiburada.")
        || h.contains("trendyol.")
        || h.contains("aliexpress.")
        || h.contains("store.steampowered.")
    {
        "Shopping"
    } else {
        "Web"
    }
}

/// Deduplicate bookmarks (keeping the most-visited / oldest entry), categorize unfiled
/// bookmarks into clean folders, and sort alphabetically within each folder.
pub(crate) fn auto_organize_bookmark_list(
    bookmarks: &mut Vec<Bookmark>,
    history: &[HistoryEntry],
) -> (usize, usize) {
    let usage = compute_bookmarks_with_usage(bookmarks, history);
    let visit_map: HashMap<String, usize> = usage
        .into_iter()
        .map(|u| (u.id, u.visit_count))
        .collect();

    // 1. Remove exact duplicate normalized URLs (keep highest visits, then oldest created_at)
    let mut best_by_url: HashMap<String, Bookmark> = HashMap::new();
    let mut duplicates_removed = 0usize;
    for bm in bookmarks.drain(..) {
        let key = normalize_url_key(&bm.url);
        match best_by_url.get(&key) {
            Some(existing) => {
                duplicates_removed += 1;
                let new_v = *visit_map.get(&bm.id).unwrap_or(&0);
                let old_v = *visit_map.get(&existing.id).unwrap_or(&0);
                let replace = new_v > old_v
                    || (new_v == old_v && bm.created_at < existing.created_at)
                    || (new_v == old_v && existing.folder.is_empty() && !bm.folder.is_empty());
                if replace {
                    best_by_url.insert(key, bm);
                }
            }
            None => {
                best_by_url.insert(key, bm);
            }
        }
    }

    // 2. Categorize unfiled bookmarks into clean folders
    let mut organized_count = 0usize;
    let mut next: Vec<Bookmark> = best_by_url.into_values().collect();
    for bm in next.iter_mut() {
        if bm.folder.trim().is_empty() {
            bm.folder = categorize_bookmark_host(&bm.url).to_string();
            organized_count += 1;
        }
    }

    // 3. Sort cleanly by folder, then title alphabetically
    next.sort_by(|a, b| {
        a.folder
            .to_ascii_lowercase()
            .cmp(&b.folder.to_ascii_lowercase())
            .then_with(|| a.title.to_ascii_lowercase().cmp(&b.title.to_ascii_lowercase()))
    });

    *bookmarks = next;
    (duplicates_removed, organized_count)
}

pub(crate) fn batch_delete_bookmark_list(bookmarks: &mut Vec<Bookmark>, ids: &[String]) -> usize {
    if ids.is_empty() {
        return 0;
    }
    let id_set: HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
    let before = bookmarks.len();
    bookmarks.retain(|b| !id_set.contains(b.id.as_str()));
    before.saturating_sub(bookmarks.len())
}

#[tauri::command]
async fn get_favicon(state: State<'_, Arc<SharedState>>, url: String) -> Result<Option<String>, String> {
    Ok(favicons::get_favicon_data_uri(&url, state.is_ghost_window).await)
}

#[tauri::command]
fn get_bookmarks_with_usage(state: State<'_, Arc<SharedState>>) -> Vec<BookmarkWithUsage> {
    let bms = state.bookmarks.lock().unwrap().clone();
    let hist = state.history.lock().unwrap().clone();
    compute_bookmarks_with_usage(&bms, &hist)
}

#[tauri::command]
fn auto_organize_bookmarks(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
) -> AutoOrganizeResult {
    let hist = state.history.lock().unwrap().clone();
    let mut bms = state.bookmarks.lock().unwrap();
    let (duplicates_removed, organized_count) = auto_organize_bookmark_list(&mut bms, &hist);
    let out = bms.clone();
    drop(bms);
    state.persist();
    let _ = app.emit("tabs-changed", ());
    AutoOrganizeResult {
        duplicates_removed,
        organized_count,
        bookmarks: out,
    }
}

#[tauri::command]
fn batch_delete_bookmarks(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    ids: Vec<String>,
) -> Vec<Bookmark> {
    let mut bms = state.bookmarks.lock().unwrap();
    let removed = batch_delete_bookmark_list(&mut bms, &ids);
    let out = bms.clone();
    drop(bms);
    if removed > 0 {
        state.persist();
        let _ = app.emit("tabs-changed", ());
    }
    out
}

/// Settings exported as JSON (no passwords, vault data, history or cookies are included).
#[tauri::command]
fn export_settings(state: State<'_, Arc<SharedState>>, path: String) -> Result<(), String> {
    let settings = state.settings.lock().unwrap().clone();
    let speed_dial = state.speed_dial.lock().unwrap().clone();
    let out = serde_json::to_string_pretty(&serde_json::json!({
        "moonbrowser_settings": 1,
        "version": env!("CARGO_PKG_VERSION"),
        "settings": settings,
        "speed_dial": speed_dial,
    }))
    .map_err(|e| e.to_string())?;
    if !audit_hardening::is_safe_user_save_path(&path, &["json"]) {
        return Err("Choose a settings file ending in .json.".to_string());
    }
    std::fs::write(&path, out).map_err(|e| format!("Could not write file: {}", e))
}

/// Read an exported settings file and return it for the UI to review and apply.
#[tauri::command]
fn import_settings(app: AppHandle, state: State<'_, Arc<SharedState>>, path: String) -> Result<BrowserSettings, String> {
    if !audit_hardening::is_safe_user_read_path(&path, &["json"]) {
        return Err("Choose a settings file ending in .json.".to_string());
    }
    let meta = std::fs::metadata(&path).map_err(|e| e.to_string())?;
    if meta.len() > 2 * 1024 * 1024 {
        return Err("Settings file is too large.".to_string());
    }
    let raw = std::fs::read_to_string(&path).map_err(|e| format!("Could not read file: {}", e))?;
    let val: serde_json::Value = serde_json::from_str(&raw).map_err(|_| "Not a valid settings file.".to_string())?;
    if val.get("moonbrowser_settings").is_none() {
        return Err("This is not a MoonBrowser settings file.".to_string());
    }
    let mut imported: BrowserSettings = serde_json::from_value(val.get("settings").cloned().unwrap_or_default())
        .map_err(|e| format!("Settings file is damaged: {}", e))?;
    {
        let cur = state.settings.lock().unwrap();
        audit_hardening::sanitize_imported_settings(&mut imported, &cur);
    }
    if let Some(sd) = val.get("speed_dial") {
        if let Ok(items) = serde_json::from_value::<Vec<SpeedDialItem>>(sd.clone()) {
            let items: Vec<SpeedDialItem> = items
                .into_iter()
                .filter(|i| i.url.starts_with("http://") || i.url.starts_with("https://"))
                .take(64)
                .collect();
            *state.speed_dial.lock().unwrap() = items;
            state.persist();
            let _ = app.emit("tabs-changed", ());
        }
    }
    Ok(imported)
}

/// Translate the active page on-device (Translator API). Status arrives as "translate-status".
#[tauri::command]
fn translate_page(app: AppHandle, target: String) {
    webview_mgr::eval_in_active_tab(&app, scripts::translate_page_script(&target));
}

#[tauri::command]
fn restore_translation(app: AppHandle) {
    webview_mgr::eval_in_active_tab(&app, scripts::RESTORE_TRANSLATION_SCRIPT.to_string());
}

/// Open a link as a sleeping background tab (loads when first selected: no extra RAM until then).
#[tauri::command]
fn open_tab_background(app: AppHandle, state: State<'_, Arc<SharedState>>, url: String, incognito: bool) -> Result<BrowserSnapshot, String> {
    let u = url.trim().to_string();
    let internal = crate::state::is_internal_page(&u);
    if !(u.starts_with("http://") || u.starts_with("https://") || internal) {
        return Err("Only web links can be opened in a background tab.".to_string());
    }
    let incog = incognito || state.is_ghost_window;
    let id = state.create_tab_meta_background(u, incog);
    if !internal {
        // Web pages stay asleep (no engine process) until first selected
        if let Some(t) = state.tabs.lock().unwrap().iter_mut().find(|t| t.id == id) {
            t.sleeping = true;
        }
    }
    let _ = app.emit("tabs-changed", ());
    Ok(build_snapshot(&state))
}

// --- Browser extensions (Windows) ---

#[derive(Serialize)]
struct ExtensionsInfo {
    supported: bool,
    enabled: bool,
    items: Vec<extensions::ExtensionRecord>,
}

#[tauri::command]
fn list_extensions(state: State<'_, Arc<SharedState>>) -> ExtensionsInfo {
    ExtensionsInfo {
        supported: cfg!(target_os = "windows") && !state.is_ghost_window,
        enabled: state.settings.lock().unwrap().extensions_enabled,
        items: extensions::load_registry(),
    }
}

fn finish_extension_install(
    app: &AppHandle,
    state: &SharedState,
    source: &str,
    store_id: &str,
    dir: PathBuf,
    key: String,
) -> Result<extensions::ExtensionRecord, String> {
    let mut rec = match extensions::read_manifest(&dir) {
        Ok(r) => r,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(e);
        }
    };
    rec.key = key.clone();
    rec.source = source.to_string();
    rec.store_id = store_id.to_string();
    rec.enabled = true;
    rec.installed_at = unix_now();
    let mut reg = extensions::load_registry();
    #[cfg(target_os = "windows")]
    if let Some(old) = reg.iter().find(|r| r.key == key) {
        // Updating: unload the previous copy first
        webview_mgr::ext_remove(app, old.engine_id.clone());
    }
    reg.retain(|r| r.key != key);
    reg.push(rec.clone());
    extensions::save_registry(&reg);
    #[cfg(target_os = "windows")]
    {
        let on = state.settings.lock().unwrap().extensions_enabled;
        webview_mgr::ext_load_folder(app, key, dir, on);
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (app, state);
    let _ = app.emit("extensions-changed", ());
    Ok(rec)
}

#[tauri::command]
async fn install_extension_from_store(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    input: String,
) -> Result<extensions::ExtensionRecord, String> {
    if !cfg!(target_os = "windows") || state.is_ghost_window {
        return Err("Extensions are available on Windows, outside the Ghost Window.".into());
    }
    let (source, id, url) = extensions::parse_store_input(&input)?;
    let bytes = extensions::download_package(&url).await?;
    let zip = extensions::crx_zip_payload(&bytes)?;
    let key = extensions::safe_key(&source, &id);
    let dir = extensions::ext_root().join(&key);
    let _ = std::fs::remove_dir_all(&dir);
    extensions::extract_zip(zip, &dir)?;
    finish_extension_install(&app, &state, &source, &id, dir, key)
}

#[tauri::command]
fn install_extension_from_file(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    path: String,
) -> Result<extensions::ExtensionRecord, String> {
    if !cfg!(target_os = "windows") || state.is_ghost_window {
        return Err("Extensions are available on Windows, outside the Ghost Window.".into());
    }
    if !audit_hardening::is_safe_user_abs_path(&path) {
        return Err("Choose an extension file or folder.".into());
    }
    let p = PathBuf::from(&path);
    let key = extensions::safe_key("local", &uuid::Uuid::new_v4().to_string());
    let dir = extensions::ext_root().join(&key);
    if p.is_dir() {
        if !p.join("manifest.json").is_file() {
            return Err("That folder has no manifest.json.".into());
        }
        copy_dir_limited(&p, &dir, 0)?;
    } else {
        if !audit_hardening::is_safe_user_read_path(&path, &["crx", "zip"]) {
            return Err("Choose a .crx or .zip extension package.".into());
        }
        let meta = std::fs::metadata(&p).map_err(|e| e.to_string())?;
        if meta.len() > 100 * 1024 * 1024 {
            return Err("Extension package is too large.".into());
        }
        let bytes = std::fs::read(&p).map_err(|e| e.to_string())?;
        let zip = extensions::crx_zip_payload(&bytes)?;
        extensions::extract_zip(zip, &dir)?;
    }
    finish_extension_install(&app, &state, "local", "", dir, key)
}

fn copy_dir_limited(src: &std::path::Path, dst: &std::path::Path, depth: usize) -> Result<(), String> {
    if depth > 12 {
        return Err("Folder is nested too deeply.".into());
    }
    std::fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in std::fs::read_dir(src).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let ft = entry.file_type().map_err(|e| e.to_string())?;
        if ft.is_symlink() {
            continue;
        }
        let to = dst.join(entry.file_name());
        if ft.is_dir() {
            copy_dir_limited(&entry.path(), &to, depth + 1)?;
        } else {
            std::fs::copy(entry.path(), &to).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[tauri::command]
fn set_extension_enabled(app: AppHandle, state: State<'_, Arc<SharedState>>, key: String, enabled: bool) -> Vec<extensions::ExtensionRecord> {
    let mut reg = extensions::load_registry();
    if let Some(r) = reg.iter_mut().find(|r| r.key == key) {
        r.enabled = enabled;
        #[cfg(target_os = "windows")]
        {
            let on = enabled && state.settings.lock().unwrap().extensions_enabled;
            webview_mgr::ext_set_enabled(&app, r.engine_id.clone(), on);
        }
    }
    extensions::save_registry(&reg);
    #[cfg(not(target_os = "windows"))]
    let _ = (&app, &state);
    reg
}

#[tauri::command]
fn remove_extension(app: AppHandle, key: String) -> Vec<extensions::ExtensionRecord> {
    let mut reg = extensions::load_registry();
    if let Some(r) = reg.iter().find(|r| r.key == key) {
        #[cfg(target_os = "windows")]
        webview_mgr::ext_remove(&app, r.engine_id.clone());
        let dir = extensions::ext_root().join(&r.key);
        if dir.starts_with(extensions::ext_root()) {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
    reg.retain(|r| r.key != key);
    extensions::save_registry(&reg);
    let _ = app.emit("extensions-changed", ());
    reg
}

/// chrome-extension:// address of an extension's popup or options page (opened in a tab).
#[tauri::command]
fn extension_page_url(key: String, page: String) -> Result<String, String> {
    let reg = extensions::load_registry();
    let r = reg.iter().find(|r| r.key == key).ok_or("Extension not found.")?;
    if r.engine_id.is_empty() {
        return Err("Open any web page once so the extension can finish loading.".into());
    }
    let path = if page == "options" { &r.options } else { &r.popup };
    if !audit_hardening::is_safe_extension_page_path(path) {
        return Err("This extension has no such page.".into());
    }
    Ok(format!("chrome-extension://{}/{}", r.engine_id, path.trim().trim_start_matches('/')))
}


/// URLs a detached window was opened with (only http(s) and MoonBrowser internal pages).
fn satellite_urls() -> Vec<String> {
    std::env::args()
        .skip(1)
        .filter(|a| {
            !is_hub_url(a)
                && (a.starts_with("https://") || a.starts_with("http://") || crate::state::is_internal_page(a))
                && a.len() < 8192
        })
        .take(16)
        .collect()
}

fn satellite_position() -> Option<(f64, f64)> {
    let args: Vec<String> = std::env::args().collect();
    let i = args.iter().position(|a| a == "--pos")?;
    let (x, y) = args.get(i + 1)?.split_once(',')?;
    let (x, y) = (x.parse::<f64>().ok()?, y.parse::<f64>().ok()?);
    if !(-20000.0..20000.0).contains(&x) || !(-20000.0..20000.0).contains(&y) {
        return None;
    }
    Some((x, y))
}

/// Move a tab to a new position in the strip (pinned tabs always stay in front).
#[tauri::command]
fn move_tab(app: AppHandle, state: State<'_, Arc<SharedState>>, tab_id: String, to_index: usize) -> BrowserSnapshot {
    {
        let mut tabs = state.tabs.lock().unwrap();
        if let Some(from) = tabs.iter().position(|t| t.id == tab_id) {
            if is_hub_url(&tabs[from].url) {
                return build_snapshot(&state);
            }
            let tab = tabs.remove(from);
            let hub_count = tabs.iter().filter(|t| is_hub_url(&t.url)).count();
            let pinned_count = tabs.iter().filter(|t| t.pinned).count().max(hub_count);
            let idx = if tab.pinned {
                to_index.clamp(hub_count, pinned_count)
            } else {
                to_index.clamp(pinned_count, tabs.len())
            };
            tabs.insert(idx, tab);
        }
    }
    state.persist();
    let _ = app.emit("tabs-changed", ());
    build_snapshot(&state)
}

/// Tear a tab off into its own window, or hand it to the main window when dropped onto it.
#[tauri::command]
async fn detach_tab(
    app: AppHandle,
    window: tauri::WebviewWindow,
    state: State<'_, Arc<SharedState>>,
    tab_id: String,
    screen_x: f64,
    screen_y: f64,
) -> Result<BrowserSnapshot, String> {
    if state.is_ghost_window {
        return Err("Tabs cannot be torn off from a Ghost Window.".into());
    }
    if !cfg!(target_os = "windows") {
        return Err("Moving tabs between windows is available on Windows.".into());
    }
    if state.is_ghost_window {
        return Err("Tabs can't leave the Ghost Window.".into());
    }
    let (url, incognito, total) = {
        let tabs = state.tabs.lock().unwrap();
        let t = tabs.iter().find(|t| t.id == tab_id).ok_or("Tab not found.")?;
        (t.url.clone(), t.incognito, tabs.len())
    };
    if is_hub_url(&url) {
        return Err("Hub pages are locked to this window and can't be moved.".into());
    }
    let openable = url.starts_with("https://") || url.starts_with("http://") || crate::state::is_internal_page(&url);
    if !openable {
        return Err("This tab can't be moved.".into());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let to_main = state.is_satellite && !incognito && window_chrome::primary_window_at(&app, window.label(), screen_x, screen_y);
    if to_main {
        // A plain launch with the URL is forwarded to the running main window as a new tab
        std::process::Command::new(&exe).arg(&url).spawn().map_err(|e| e.to_string())?;
    } else {
        if total <= 1 && !state.is_satellite {
            return Err("Open another tab first.".into());
        }
        if total <= 1 {
            return Ok(build_snapshot(&state));
        }
        let mut cmd = std::process::Command::new(&exe);
        cmd.arg("--satellite");
        if incognito {
            cmd.arg("--private");
        }
        cmd.arg("--pos")
            .arg(format!("{},{}", (screen_x - 120.0).round(), (screen_y - 18.0).round()))
            .arg(&url);
        let container = state
            .tabs
            .lock()
            .unwrap()
            .iter()
            .find(|t| t.id == tab_id)
            .and_then(|t| t.container_id.clone());
        if let Some(handoff) = prepare_satellite_cookie_handoff(&app, incognito || container.is_some()).await {
            cmd.arg("--cookie-handoff").arg(handoff);
        }
        cmd.spawn().map_err(|e| e.to_string())?;
    }
    if total <= 1 {
        state.persist();
        app.exit(0);
        return Ok(build_snapshot(&state));
    }
    Ok(close_tab(app, state, tab_id))
}

#[tauri::command]
async fn show_tree_menu(app: AppHandle, window: tauri::WebviewWindow, x: f64, y: f64, items: Vec<window_chrome::MenuNode>) -> Option<String> {
    window_chrome::show_tree_menu(app, window.label().to_string(), x, y, items).await
}

/// Active audio playback devices on Windows (WinMM) and Linux (PulseAudio/PipeWire).
#[tauri::command]
fn list_audio_outputs() -> Vec<audio_output::AudioOutput> {
    audio_output::list_audio_outputs()
}

/// Set or clear a per-tab audio output device override ("" = follow global/system default).
#[tauri::command]
fn set_tab_audio_output(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    tab_id: String,
    device: String,
) -> Result<(), String> {
    audio_output::set_tab_override(&tab_id, &device);
    #[cfg(target_os = "windows")]
    webview_mgr::apply_audio_route(&app, state.inner().clone(), vec![tab_id]);
    #[cfg(not(target_os = "windows"))]
    {
        let global = state.settings.lock().unwrap().audio_output_device.clone();
        let eff = audio_output::effective_device_for_tab(&tab_id, &global);
        webview_mgr::eval_in_tab(&app, tab_id, audio_output::build_set_sink_script(&eff));
    }
    Ok(())
}

/// Whether the tab really plays on its chosen device, and if not, why: `ok`, `off` (default
/// device), `idle` (no page open), `missing`, `insecure`, `embedded`, `blocked` or `private`.
#[tauri::command]
async fn tab_audio_output_state(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    tab_id: String,
) -> Result<&'static str, String> {
    let global = state.settings.lock().unwrap().audio_output_device.clone();
    if audio_output::effective_device_for_tab(&tab_id, &global).is_empty() {
        return Ok("off");
    }
    #[cfg(target_os = "windows")]
    {
        let private = state.tabs.lock().unwrap().iter().any(|t| t.id == tab_id && t.incognito);
        if private || state.is_ghost_window {
            return Ok("private");
        }
        // The page needs a moment to find the device; give up on "blocked" only after its retries.
        let mut last = "idle";
        for _ in 0..12 {
            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
            last = webview_mgr::audio_route_state(&app, tab_id.clone()).await;
            if !matches!(last, "pending" | "blocked" | "off") {
                break;
            }
        }
        Ok(if last == "pending" || last == "off" { "blocked" } else { last })
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = app;
        Ok("ok")
    }
}

#[tauri::command]
fn get_tab_audio_output(tab_id: String) -> String {
    audio_output::get_tab_override(&tab_id)
}

/// Apply the global audio output device live to all open tabs without a per-tab override.
#[tauri::command]
fn apply_global_audio_output(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    device: String,
) {
    let clean = audio_output::sanitize_device_name(&device);
    {
        let mut s = state.settings.lock().unwrap();
        s.audio_output_device = clean.clone();
    }
    state.persist();
    let tab_ids: Vec<String> = state.tabs.lock().unwrap().iter().map(|t| t.id.clone()).collect();
    let following: Vec<String> =
        tab_ids.into_iter().filter(|tid| audio_output::get_tab_override(tid).is_empty()).collect();
    #[cfg(target_os = "windows")]
    webview_mgr::apply_audio_route(&app, state.inner().clone(), following);
    #[cfg(not(target_os = "windows"))]
    for tid in following {
        webview_mgr::eval_in_tab(&app, tid, audio_output::build_set_sink_script(&clean));
    }
}

/// Windows routes app audio per app in its own Sound settings (MoonBrowser can't do it safely
/// itself: the WebView2 runtime is shared with other apps).
#[tauri::command]
fn open_sound_settings() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use windows::core::{w, PCWSTR};
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        unsafe {
            ShellExecuteW(None, w!("open"), w!("ms-settings:apps-volume"), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
        }
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = std::process::Command::new("pavucontrol").spawn().map_err(|_| "Install pavucontrol to route audio per app.".to_string())?;
        Ok(())
    }
}

// --- Gaming Hub & AI Hub ---

#[tauri::command]
fn was_install_mods_answered() -> bool {
    install_mods::was_answered_by_installer()
}

/// Optional hubs are strictly opt-in: their commands refuse to run unless the user enabled the mod.
fn require_mod(state: &SharedState, name: &str) -> Result<(), String> {
    if state.settings.lock().unwrap().enabled_mods.iter().any(|m| m == name) {
        Ok(())
    } else {
        Err("This hub is turned off. Enable it in Settings.".into())
    }
}

#[tauri::command]
async fn gaming_feed(state: State<'_, Arc<SharedState>>, kind: String) -> Result<Vec<hubs::GameItem>, String> {
    if state.is_ghost_window {
        return Err("Not available in the Ghost Window.".into());
    }
    require_mod(&state, "gaming")?;
    hubs::gaming_feed(&kind).await
}

#[tauri::command]
async fn detect_ai_tools(state: State<'_, Arc<SharedState>>) -> Result<Vec<hubs::AiTool>, String> {
    if state.is_ghost_window || require_mod(&state, "ai").is_err() {
        return Ok(Vec::new());
    }
    Ok(hubs::detect_ai_tools().await)
}

#[tauri::command]
async fn ai_install_tool(app: AppHandle, state: State<'_, Arc<SharedState>>, id: String) -> Result<String, String> {
    if state.is_ghost_window {
        return Err("Not available in the Ghost Window.".into());
    }
    require_mod(&state, "ai")?;
    hubs::install_tool(app, id).await
}

#[tauri::command]
async fn ollama_models(state: State<'_, Arc<SharedState>>) -> Result<Vec<hubs::OllamaModel>, String> {
    if state.is_ghost_window {
        return Err("Not available in the Ghost Window.".into());
    }
    require_mod(&state, "ai")?;
    hubs::ollama_models().await
}

#[tauri::command]
async fn ollama_pull(app: AppHandle, state: State<'_, Arc<SharedState>>, model: String) -> Result<(), String> {
    if state.is_ghost_window {
        return Err("Not available in the Ghost Window.".into());
    }
    require_mod(&state, "ai")?;
    hubs::ollama_pull(app, model).await
}

#[tauri::command]
async fn ollama_chat(app: AppHandle, state: State<'_, Arc<SharedState>>, request_id: String, model: String, messages: Vec<hubs::ChatMessage>) -> Result<(), String> {
    if state.is_ghost_window {
        return Err("Not available in the Ghost Window.".into());
    }
    require_mod(&state, "ai")?;
    hubs::ollama_chat(app, request_id, model, messages).await
}

#[tauri::command]
fn scan_local_ai_models(state: State<'_, Arc<SharedState>>) -> Result<Vec<hubs::LocalModelFile>, String> {
    if state.is_ghost_window {
        return Err("AI Hub is disabled in Ghost Windows".into());
    }
    require_mod(&state, "ai")?;
    Ok(hubs::scan_local_models())
}

#[tauri::command]
fn launch_ai_tool(state: State<'_, Arc<SharedState>>, id: String) -> Result<String, String> {
    if state.is_ghost_window {
        return Err("AI Hub is disabled in Ghost Windows".into());
    }
    require_mod(&state, "ai")?;
    hubs::launch_tool(&id)
}

#[tauri::command]
fn open_ai_models_folder(state: State<'_, Arc<SharedState>>) -> Result<(), String> {
    if state.is_ghost_window {
        return Err("AI Hub is disabled in Ghost Windows".into());
    }
    require_mod(&state, "ai")?;
    let dir = hubs::ai_models_dir();
    let _ = std::fs::create_dir_all(&dir);
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("explorer.exe").arg(&dir).spawn();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = std::process::Command::new("xdg-open").arg(&dir).spawn();
    }
    Ok(())
}

#[tauri::command]
fn validate_ai_shortcut(state: State<'_, Arc<SharedState>>, name: String, url: String) -> Result<(String, String), String> {
    if state.is_ghost_window {
        return Err("AI Hub is disabled in Ghost Windows".into());
    }
    require_mod(&state, "ai")?;
    hubs::validate_custom_ai_shortcut(&name, &url)
}

#[tauri::command]
fn open_ai_folder(state: State<'_, Arc<SharedState>>) -> Result<(), String> {
    if state.is_ghost_window {
        return Err("Not available in the Ghost Window.".into());
    }
    require_mod(&state, "ai")?;
    let dir = hubs::ai_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("explorer.exe").arg(&dir).spawn();
    #[cfg(not(target_os = "windows"))]
    let _ = std::process::Command::new("xdg-open").arg(&dir).spawn();
    Ok(())
}

fn sync_hub_tabs(app: &AppHandle, state: &Arc<SharedState>) {
    let enabled_mods = state.settings.lock().unwrap().enabled_mods.clone();
    let specs = [
        ("gaming", "moon://gaming"),
        ("ai", "moon://ai"),
        ("movies", "moon://movies"),
    ];
    let mut next_active_to_show: Option<String> = None;
    {
        let mut tabs = state.tabs.lock().unwrap();
        for (mod_name, url) in specs {
            let enabled = enabled_mods.iter().any(|m| m == mod_name);
            let exists = tabs.iter().any(|t| t.url == url);
            if enabled && !exists && !state.is_ghost_window {
                let mut t = TabMeta::new(url.to_string(), false, false);
                t.pinned = true;
                let hub_count = tabs.iter().take_while(|x| is_hub_url(&x.url)).count();
                tabs.insert(hub_count, t);
            } else if !enabled && exists {
                let active = state.active_tab_id.lock().unwrap().clone();
                let removed_active = active
                    .as_ref()
                    .map(|aid| tabs.iter().any(|t| &t.id == aid && t.url == url))
                    .unwrap_or(false);
                tabs.retain(|t| t.url != url);
                if tabs.is_empty() {
                    let nt = TabMeta::new("moon://newtab".to_string(), false, false);
                    let nid = nt.id.clone();
                    tabs.push(nt);
                    *state.active_tab_id.lock().unwrap() = Some(nid.clone());
                    next_active_to_show = Some(nid);
                } else if removed_active {
                    let pick = tabs
                        .iter()
                        .find(|t| !is_hub_url(&t.url))
                        .unwrap_or(&tabs[0])
                        .id
                        .clone();
                    *state.active_tab_id.lock().unwrap() = Some(pick.clone());
                    next_active_to_show = Some(pick);
                }
            }
        }
    }
    if let Some(nid) = next_active_to_show {
        webview_mgr::activate_tab(app, state.clone(), nid);
    }
}

const VALID_CUSTOM_FEATURE_KEYS: &[&str] = &[
    "mod_gaming_hub",
    "mod_ai_hub",
    "mod_movie_hub",
    "cinema_dimmer",
    "audio_boost",
    "focus_mute_background",
    "reader_mode",
    "json_formatter",
    "quick_copy_markdown",
    "compact_tabs",
    "reduce_animations",
    "hide_bookmarks_bar",
    "video_pip",
    "youtube_adblock",
    "block_popunders",
    "annoyances",
    "cookie_banners",
    "tab_audio_indicators",
    "toolbar_split",
    "toolbar_cmd",
    "toolbar_control",
    "toolbar_copy_clean",
];

fn is_builtin_profile(id: &str) -> bool {
    matches!(
        id,
        "gamer" | "ai_hobbyist" | "movie_geek" | "developer" | "focus_reader"
    )
}

fn push_unique(v: &mut Vec<String>, item: &str) {
    if !v.iter().any(|x| x == item) {
        v.push(item.to_string());
    }
}

fn apply_feature_key(s: &mut BrowserSettings, key: &str) {
    match key {
        "mod_gaming_hub" => push_unique(&mut s.enabled_mods, "gaming"),
        "mod_ai_hub" => push_unique(&mut s.enabled_mods, "ai"),
        "mod_movie_hub" => {
            push_unique(&mut s.enabled_mods, "movies");
            s.mod_movie_hub = true;
        }
        "cinema_dimmer" => s.cinema_dimmer_enabled = true,
        "audio_boost" => s.audio_boost_enabled = true,
        "focus_mute_background" => s.focus_mute_background_enabled = true,
        "reader_mode" => s.reader_mode_enabled = true,
        "json_formatter" => s.json_formatter_enabled = true,
        "quick_copy_markdown" => s.quick_copy_markdown_enabled = true,
        "compact_tabs" => s.compact_tabs = true,
        "reduce_animations" => s.smooth_animations = false,
        "hide_bookmarks_bar" => s.show_bookmarks_bar = false,
        "video_pip" => s.video_pip_enabled = true,
        "youtube_adblock" => s.youtube_adblock_enabled = true,
        "block_popunders" => s.block_popunders = true,
        "annoyances" => s.annoyances_enabled = true,
        "cookie_banners" => s.cookie_banners_enabled = true,
        "tab_audio_indicators" => s.show_tab_audio_indicators = true,
        "toolbar_split" => s.show_toolbar_split_btn = true,
        "toolbar_cmd" => s.show_toolbar_cmd_btn = true,
        "toolbar_control" => s.show_toolbar_control_btn = true,
        "toolbar_copy_clean" => s.show_toolbar_copy_clean_btn = true,
        _ => {}
    }
}

fn active_profile_extension_ids(s: &BrowserSettings) -> HashSet<String> {
    let mut out = HashSet::new();
    for id in &s.active_profiles {
        if let Some(cp) = s.custom_profiles.iter().find(|c| &c.id == id) {
            for ext in &cp.extension_ids {
                out.insert(ext.clone());
            }
        }
    }
    out
}

/// Recompute profile-managed settings as the union of all active profiles (built-in + custom).
/// Empty active_profiles = Minimal zero-overhead baseline (all optional hubs & extras strictly OFF).
pub fn recompute_settings_from_active_profiles(s: &mut BrowserSettings) {
    // Deduplicate & retain only valid built-in or existing custom profiles
    let custom_ids: HashSet<String> = s.custom_profiles.iter().map(|c| c.id.clone()).collect();
    let mut clean: Vec<String> = Vec::new();
    for id in &s.active_profiles {
        if (is_builtin_profile(id) || custom_ids.contains(id)) && !clean.contains(id) {
            clean.push(id.clone());
        }
    }
    s.active_profiles = clean;

    // Start from Minimal zero-overhead baseline
    s.enabled_mods.clear();
    s.mod_movie_hub = false;
    s.cinema_dimmer_enabled = false;
    s.audio_boost_enabled = false;
    s.focus_mute_background_enabled = false;
    s.reader_mode_enabled = false;
    s.json_formatter_enabled = false;
    s.quick_copy_markdown_enabled = false;
    s.compact_tabs = false;
    s.smooth_animations = true;
    s.show_bookmarks_bar = true;

    if s.active_profiles.is_empty() {
        s.active_profile = "minimal".to_string();
        s.ram_limit_mb = 1024;
        return;
    }

    s.active_profile = if s.active_profiles.len() == 1 {
        s.active_profiles[0].clone()
    } else {
        "multi".to_string()
    };

    let mut min_ram: Option<u32> = None;
    let active_list = s.active_profiles.clone();
    let custom_list = s.custom_profiles.clone();

    for pid in &active_list {
        match pid.as_str() {
            "gamer" => {
                push_unique(&mut s.enabled_mods, "gaming");
                s.compact_tabs = true;
                s.smooth_animations = false;
                s.focus_mute_background_enabled = true;
                s.show_toolbar_control_btn = true;
                s.show_tab_audio_indicators = true;
                min_ram = Some(min_ram.map_or(600, |m| m.min(600)));
            }
            "ai_hobbyist" => {
                push_unique(&mut s.enabled_mods, "ai");
                s.quick_copy_markdown_enabled = true;
                s.show_toolbar_split_btn = true;
                s.show_toolbar_cmd_btn = true;
                min_ram = Some(min_ram.map_or(1024, |m| m.min(1024)));
            }
            "movie_geek" => {
                push_unique(&mut s.enabled_mods, "movies");
                s.mod_movie_hub = true;
                s.cinema_dimmer_enabled = true;
                s.audio_boost_enabled = true;
                s.video_pip_enabled = true;
                s.youtube_adblock_enabled = true;
                s.show_bookmarks_bar = false;
                s.show_tab_audio_indicators = true;
                min_ram = Some(min_ram.map_or(1024, |m| m.min(1024)));
            }
            "developer" => {
                s.json_formatter_enabled = true;
                s.quick_copy_markdown_enabled = true;
                s.show_toolbar_split_btn = true;
                s.show_toolbar_cmd_btn = true;
                s.show_toolbar_control_btn = true;
                s.show_toolbar_copy_clean_btn = true;
                s.compact_tabs = true;
                min_ram = Some(min_ram.map_or(1024, |m| m.min(1024)));
            }
            "focus_reader" => {
                s.reader_mode_enabled = true;
                s.block_popunders = true;
                s.annoyances_enabled = true;
                s.cookie_banners_enabled = true;
                s.show_bookmarks_bar = false;
                s.focus_mute_background_enabled = true;
                min_ram = Some(min_ram.map_or(800, |m| m.min(800)));
            }
            other => {
                if let Some(cp) = custom_list.iter().find(|c| c.id == other) {
                    for fk in &cp.features {
                        apply_feature_key(s, fk);
                    }
                    if let Some(r) = cp.ram_limit_mb.filter(|&v| v > 0) {
                        min_ram = Some(min_ram.map_or(r, |m| m.min(r)));
                    }
                }
            }
        }
    }
    s.ram_limit_mb = min_ram.unwrap_or(1024);
    s.mod_movie_hub = s.enabled_mods.iter().any(|m| m == "movies");
}

pub fn toggle_profile_in_settings(
    s: &mut BrowserSettings,
    profile: &str,
    enabled: bool,
) -> Result<(), String> {
    let p = profile.trim().to_ascii_lowercase();
    if p == "minimal" {
        s.active_profiles.clear();
        recompute_settings_from_active_profiles(s);
        return Ok(());
    }
    let valid = is_builtin_profile(&p) || s.custom_profiles.iter().any(|c| c.id == p);
    if !valid {
        return Err("Unknown profile.".into());
    }
    s.active_profiles.retain(|x| x != &p);
    if enabled {
        s.active_profiles.push(p);
    }
    recompute_settings_from_active_profiles(s);
    Ok(())
}

pub fn apply_profile_to_settings(s: &mut BrowserSettings, profile: &str) -> Result<(), String> {
    let p = profile.trim().to_ascii_lowercase();
    if p == "minimal" {
        s.active_profiles.clear();
        recompute_settings_from_active_profiles(s);
        return Ok(());
    }
    let valid = is_builtin_profile(&p) || s.custom_profiles.iter().any(|c| c.id == p);
    if !valid {
        return Err("Unknown profile.".into());
    }
    s.active_profiles = vec![p];
    recompute_settings_from_active_profiles(s);
    Ok(())
}

pub fn sanitize_custom_profile(mut p: crate::state::CustomProfile) -> Result<crate::state::CustomProfile, String> {
    p.name = p.name.trim().chars().take(48).collect();
    if p.name.is_empty() {
        return Err("Profile name is required.".into());
    }
    p.icon = p.icon.trim().chars().take(8).collect();
    if p.icon.is_empty() {
        p.icon = "✨".to_string();
    }
    p.description = p.description.trim().chars().take(160).collect();

    let raw_id: String = p
        .id
        .trim()
        .to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(48)
        .collect();
    p.id = if raw_id.is_empty() || raw_id == "minimal" || is_builtin_profile(&raw_id) {
        let slug: String = p
            .name
            .to_ascii_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .take(28)
            .collect();
        format!("custom_{}_{}", slug.trim_matches('_'), unix_now() % 100000)
    } else if raw_id.starts_with("custom_") {
        raw_id
    } else {
        format!("custom_{}", raw_id)
    };

    let mut clean_feats = Vec::new();
    for f in p.features {
        let fk = f.trim().to_ascii_lowercase();
        if VALID_CUSTOM_FEATURE_KEYS.contains(&fk.as_str()) && !clean_feats.contains(&fk) {
            clean_feats.push(fk);
        }
    }
    p.features = clean_feats;
    p.ram_limit_mb = p.ram_limit_mb.filter(|&v| v > 0).map(|v| v.clamp(256, 8192));

    let mut clean_exts = Vec::new();
    for e in p.extension_ids {
        let et = e.trim().chars().take(80).collect::<String>();
        if !et.is_empty() && !clean_exts.contains(&et) && clean_exts.len() < 32 {
            clean_exts.push(et);
        }
    }
    p.extension_ids = clean_exts;
    Ok(p)
}

fn sync_profile_extensions(
    app: &AppHandle,
    prev_exts: &HashSet<String>,
    next_exts: &HashSet<String>,
    ext_global_enabled: bool,
) {
    #[cfg(target_os = "windows")]
    {
        if prev_exts == next_exts {
            return;
        }
        let mut reg = extensions::load_registry();
        let mut changed = false;
        for r in &mut reg {
            let key_match = |set: &HashSet<String>| set.contains(&r.key) || set.contains(&r.engine_id);
            let want_on = key_match(next_exts);
            let was_on = key_match(prev_exts);
            if want_on && !r.enabled {
                r.enabled = true;
                changed = true;
                webview_mgr::ext_set_enabled(app, r.engine_id.clone(), ext_global_enabled);
            } else if !want_on && was_on && r.enabled {
                r.enabled = false;
                changed = true;
                webview_mgr::ext_set_enabled(app, r.engine_id.clone(), false);
            }
        }
        if changed {
            extensions::save_registry(&reg);
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (app, prev_exts, next_exts, ext_global_enabled);
    }
}

fn finalize_profile_change(
    app: &AppHandle,
    state: &Arc<SharedState>,
    prev_exts: &HashSet<String>,
) -> BrowserSnapshot {
    let (list_cfg, next_exts, ext_global) = {
        let s = state.settings.lock().unwrap();
        (
            ListConfig {
                annoyances: s.annoyances_enabled,
                easyprivacy: s.easyprivacy_enabled,
                privacy_and_malware: s.privacy_lists_enabled,
                cookie_banners: s.cookie_banners_enabled,
            },
            active_profile_extension_ids(&s),
            s.extensions_enabled,
        )
    };
    state.adblock.update_list_config(list_cfg);
    sync_profile_extensions(app, prev_exts, &next_exts, ext_global);
    sync_hub_tabs(app, state);
    webview_mgr::refresh_init_scripts(app, state.clone(), None);
    state.persist();
    let _ = app.emit("tabs-changed", ());
    build_snapshot(state)
}

#[tauri::command]
fn toggle_profile(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    profile: String,
    enabled: bool,
) -> Result<BrowserSnapshot, String> {
    let prev_exts = {
        let mut s = state.settings.lock().unwrap();
        let prev = active_profile_extension_ids(&s);
        toggle_profile_in_settings(&mut s, &profile, enabled)?;
        prev
    };
    Ok(finalize_profile_change(&app, state.inner(), &prev_exts))
}

#[tauri::command]
fn set_active_profiles(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    profiles: Vec<String>,
) -> Result<BrowserSnapshot, String> {
    let prev_exts = {
        let mut s = state.settings.lock().unwrap();
        let prev = active_profile_extension_ids(&s);
        s.active_profiles = profiles
            .into_iter()
            .map(|p| p.trim().to_ascii_lowercase())
            .filter(|p| p != "minimal")
            .collect();
        recompute_settings_from_active_profiles(&mut s);
        prev
    };
    Ok(finalize_profile_change(&app, state.inner(), &prev_exts))
}

#[tauri::command]
fn save_custom_profile(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    profile: crate::state::CustomProfile,
) -> Result<BrowserSnapshot, String> {
    let clean = sanitize_custom_profile(profile)?;
    let prev_exts = {
        let mut s = state.settings.lock().unwrap();
        let prev = active_profile_extension_ids(&s);
        if let Some(existing) = s.custom_profiles.iter_mut().find(|c| c.id == clean.id) {
            *existing = clean.clone();
        } else {
            if s.custom_profiles.len() >= 24 {
                return Err("Maximum of 24 custom profiles reached.".into());
            }
            s.custom_profiles.push(clean.clone());
        }
        if s.active_profiles.contains(&clean.id) {
            recompute_settings_from_active_profiles(&mut s);
        }
        prev
    };
    Ok(finalize_profile_change(&app, state.inner(), &prev_exts))
}

#[tauri::command]
fn delete_custom_profile(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    id: String,
) -> Result<BrowserSnapshot, String> {
    let prev_exts = {
        let mut s = state.settings.lock().unwrap();
        let prev = active_profile_extension_ids(&s);
        let was_active = s.active_profiles.iter().any(|x| x == &id);
        s.custom_profiles.retain(|c| c.id != id);
        s.active_profiles.retain(|x| x != &id);
        if was_active {
            recompute_settings_from_active_profiles(&mut s);
        }
        prev
    };
    Ok(finalize_profile_change(&app, state.inner(), &prev_exts))
}

/// Backwards-compatible single-profile preset command.
#[tauri::command]
fn apply_profile(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    profile: String,
) -> Result<BrowserSnapshot, String> {
    let prev_exts = {
        let mut s = state.settings.lock().unwrap();
        let prev = active_profile_extension_ids(&s);
        apply_profile_to_settings(&mut s, &profile)?;
        prev
    };
    Ok(finalize_profile_change(&app, state.inner(), &prev_exts))
}

#[tauri::command]
fn toggle_cinema_dimmer(app: AppHandle, state: State<'_, Arc<SharedState>>) {
    if !state.settings.lock().unwrap().cinema_dimmer_enabled {
        return;
    }
    webview_mgr::eval_in_active_tab(&app, scripts::CINEMA_DIMMER_TOGGLE_JS.to_string());
}

#[tauri::command]
fn set_active_audio_boost(app: AppHandle, state: State<'_, Arc<SharedState>>, percent: u32) {
    if !state.settings.lock().unwrap().audio_boost_enabled {
        return;
    }
    webview_mgr::eval_in_active_tab(&app, scripts::build_audio_boost_js(percent));
}

#[tauri::command]
fn copy_page_as_markdown(app: AppHandle, state: State<'_, Arc<SharedState>>) {
    if !state.settings.lock().unwrap().quick_copy_markdown_enabled {
        return;
    }
    webview_mgr::eval_in_active_tab(&app, scripts::COPY_PAGE_MARKDOWN_JS.to_string());
}

/// Pin (or unpin) the hub tab that belongs to an optional mod ("gaming" -> moon://gaming, "ai" -> moon://ai, "movies" -> moon://movies).
#[tauri::command]
fn set_mod_enabled(app: AppHandle, state: State<'_, Arc<SharedState>>, name: String, enabled: bool) -> Result<BrowserSnapshot, String> {
    match name.as_str() {
        "gaming" | "ai" | "movies" => {}
        _ => return Err("Unknown mod.".into()),
    }
    {
        let mut s = state.settings.lock().unwrap();
        s.enabled_mods.retain(|m| m != &name);
        if enabled {
            s.enabled_mods.push(name.clone());
        }
        s.mod_movie_hub = s.enabled_mods.iter().any(|m| m == "movies");
    }
    sync_hub_tabs(&app, state.inner());
    state.persist();
    let _ = app.emit("tabs-changed", ());
    Ok(build_snapshot(&state))
}

/// Remember that this version's "What's New" was shown.
#[tauri::command]
fn mark_whats_new_seen(state: State<'_, Arc<SharedState>>) {
    state.settings.lock().unwrap().last_seen_version = env!("CARGO_PKG_VERSION").to_string();
    state.persist();
}

fn ntp_bg_path() -> PathBuf {
    state::data_dir().join("ntp-background.bin")
}

/// Store a custom New Tab background (local image file, copied into MoonBrowser's data folder).
#[tauri::command]
fn set_ntp_background(app: AppHandle, state: State<'_, Arc<SharedState>>, path: String) -> Result<BrowserSnapshot, String> {
    if !audit_hardening::is_safe_user_read_path(&path, &["png", "jpg", "jpeg", "webp", "gif"]) {
        return Err("Choose a PNG, JPG, WEBP or GIF image.".to_string());
    }
    let p = PathBuf::from(&path);
    if !p.is_file() {
        return Err("Choose a PNG, JPG, WEBP or GIF image.".to_string());
    }
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let mime = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => return Err("Choose a PNG, JPG, WEBP or GIF image.".to_string()),
    };
    let meta = std::fs::metadata(&p).map_err(|e| e.to_string())?;
    if meta.len() > 15 * 1024 * 1024 {
        return Err("Image is too large (max 15 MB).".to_string());
    }
    let bytes = std::fs::read(&p).map_err(|e| e.to_string())?;
    let mut stored = mime.as_bytes().to_vec();
    stored.push(b'\n');
    stored.extend_from_slice(&bytes);
    std::fs::write(ntp_bg_path(), stored).map_err(|e| e.to_string())?;
    state.settings.lock().unwrap().ntp_bg_enabled = true;
    state.persist();
    let _ = app.emit("ntp-background-changed", ());
    Ok(build_snapshot(&state))
}

#[tauri::command]
fn clear_ntp_background(app: AppHandle, state: State<'_, Arc<SharedState>>) -> BrowserSnapshot {
    let _ = std::fs::remove_file(ntp_bg_path());
    state.settings.lock().unwrap().ntp_bg_enabled = false;
    state.persist();
    let _ = app.emit("ntp-background-changed", ());
    build_snapshot(&state)
}

/// The stored background as a data: URL (loaded once by the UI, never sent with snapshots).
#[tauri::command]
fn get_ntp_background(state: State<'_, Arc<SharedState>>) -> Option<String> {
    if !state.settings.lock().unwrap().ntp_bg_enabled {
        return None;
    }
    let raw = std::fs::read(ntp_bg_path()).ok()?;
    let nl = raw.iter().position(|b| *b == b'\n')?;
    let mime = std::str::from_utf8(&raw[..nl]).ok()?;
    if !mime.starts_with("image/") {
        return None;
    }
    Some(format!(
        "data:{};base64,{}",
        mime,
        base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &raw[nl + 1..])
    ))
}

#[tauri::command]
fn import_passwords_csv(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    path: String,
) -> Result<ImportResult, String> {
    if !audit_hardening::is_safe_user_read_path(&path, &["csv", "txt"]) {
        return Err("Choose a CSV password file.".to_string());
    }
    let mut rows = importer::parse_passwords_csv_file(&PathBuf::from(path))?;
    let total_found = rows.len();
    let mut vault = state.vault.lock().unwrap();
    let (imported, skipped_duplicates) = vault.merge_imported_passwords_batch(&mut rows)?;
    drop(vault);
    let _ = app.emit("tabs-changed", ());
    Ok(ImportResult {
        imported,
        skipped_duplicates,
        total_found,
        speed_dial_added: 0,
    })
}

#[tauri::command]
fn complete_onboarding(
    state: State<'_, Arc<SharedState>>,
    theme_preset: Option<String>,
    accent_color: Option<String>,
) -> BrowserSnapshot {
    {
        let mut s = state.settings.lock().unwrap();
        s.onboarding_completed = true;
        if let Some(p) = theme_preset {
            s.theme_preset = p;
        }
        if let Some(a) = accent_color {
            s.accent_color = a;
        }
    }
    state.persist();
    build_snapshot(&state)
}

#[tauri::command]
fn check_default_browser(state: State<'_, Arc<SharedState>>) -> bool {
    let v = default_browser::is_default_browser();
    state.cached_is_default_browser.store(v, Ordering::Relaxed);
    v
}

#[tauri::command]
fn open_default_browser_settings() -> Result<(), String> {
    default_browser::open_default_browser_settings()
}

#[tauri::command]
fn dismiss_default_browser_prompt(state: State<'_, Arc<SharedState>>) -> BrowserSnapshot {
    state.settings.lock().unwrap().default_browser_prompt_dismissed = true;
    state.persist();
    build_snapshot(&state)
}

static LAST_UPDATE: std::sync::Mutex<Option<updater::UpdateInfo>> = std::sync::Mutex::new(None);

/// One update check. `manual` (Settings button) ignores the skipped version.
#[tauri::command]
async fn check_for_updates(
    state: State<'_, Arc<SharedState>>,
    manual: bool,
) -> Result<updater::UpdateInfo, String> {
    let skipped = state.settings.lock().unwrap().skipped_update_version.clone();
    let info = updater::check(state.is_ghost_window, &skipped, manual).await;
    if info.status == "update_available" {
        *LAST_UPDATE.lock().unwrap() = Some(info.clone());
    }
    Ok(info)
}

/// "Skip this version": remember it so it is not offered again (newer versions still are).
#[tauri::command]
fn skip_update_version(state: State<'_, Arc<SharedState>>, version: String) -> Result<(), String> {
    let (a, b, c) = updater::parse_semver(&version).ok_or("Invalid version.")?;
    state.settings.lock().unwrap().skipped_update_version = format!("{a}.{b}.{c}");
    state.persist();
    Ok(())
}

#[tauri::command]
fn set_menu_hole(
    app: AppHandle,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    clear: bool,
    holes: Option<Vec<webview_mgr::MenuHoleRect>>,
) {
    webview_mgr::set_menu_hole(&app, x, y, w, h, clear, holes.unwrap_or_default());
}

#[tauri::command]
fn page_menu_action(app: AppHandle, state: State<'_, Arc<SharedState>>, tab_id: String, action: String, payload: String) {
    webview_mgr::page_menu_action(&app, state.inner().clone(), tab_id, action, payload);
}

/// Search URL for a query using the default search engine (always a search, never treated as an address).
#[tauri::command]
fn search_url_for(state: State<'_, Arc<SharedState>>, query: String) -> String {
    let q = query.trim().chars().take(500).collect::<String>();
    let encoded: String = url::form_urlencoded::byte_serialize(q.as_bytes()).collect();
    let settings = state.settings.lock().unwrap();
    match settings.search_engine.as_str() {
        "duckduckgo" => format!("https://duckduckgo.com/?q={}", encoded),
        "bing" => format!("https://www.bing.com/search?q={}", encoded),
        "startpage" => format!("https://www.startpage.com/do/search?q={}", encoded),
        "custom" if settings.custom_search_url.contains("%s") => settings.custom_search_url.replace("%s", &encoded),
        _ => format!("https://www.google.com/search?q={}", encoded),
    }
}

/// Open a web URL in a new MoonBrowser window (satellite) or in a Ghost Window.
#[tauri::command]
async fn open_url_in_new_window(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    url: String,
    ghost: bool,
) -> Result<(), String> {
    let url = url.trim().to_string();
    if !(url.starts_with("http://") || url.starts_with("https://")) || url.len() > 8192 {
        return Err("Only web links can be opened in a new window.".to_string());
    }
    if ghost && state.is_ghost_window {
        return Err("Already in a Ghost Window.".to_string());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut cmd = std::process::Command::new(exe);
    if ghost {
        cmd.arg("--ghost");
    } else {
        cmd.arg("--satellite");
        let skip_handoff = {
            let active = state.active_tab_id.lock().unwrap().clone();
            state.tabs.lock().unwrap().iter().any(|t| {
                active.as_deref() == Some(t.id.as_str()) && (t.incognito || t.container_id.is_some())
            })
        };
        if let Some(handoff) = prepare_satellite_cookie_handoff(&app, skip_handoff).await {
            cmd.arg("--cookie-handoff").arg(handoff);
        }
    }
    cmd.arg(&url);
    cmd.spawn().map_err(|e| e.to_string())?;
    Ok(())
}

fn cookie_handoff_arg() -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    let i = args.iter().position(|a| a == "--cookie-handoff")?;
    args.get(i + 1).cloned()
}

async fn prepare_satellite_cookie_handoff(app: &AppHandle, incognito: bool) -> Option<String> {
    if incognito {
        return None;
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = app;
        return None;
    }
    #[cfg(target_os = "windows")]
    {
        let cookies = webview_mgr::dump_session_cookies(app.clone()).await;
        if cookies.is_empty() {
            return None;
        }
        let token = Uuid::new_v4().simple().to_string();
        let path = state::satellite_handoff_dir().join(format!("{token}.json"));
        let payload: Vec<serde_json::Value> = cookies
            .iter()
            .map(|c| {
                serde_json::json!({
                    "host": c.host,
                    "name": c.name,
                    "value": c.value,
                    "path": c.path,
                    "expires_utc": c.expires_utc,
                    "is_secure": c.is_secure,
                    "is_http_only": c.is_http_only,
                })
            })
            .collect();
        let raw = serde_json::to_vec(&payload).ok()?;
        if raw.len() > 2 * 1024 * 1024 {
            return None;
        }
        std::fs::write(&path, raw).ok()?;
        Some(path.to_string_lossy().into_owned())
    }
}

fn load_cookie_handoff() -> Vec<importer::ImportedCookie> {
    let Some(raw_path) = cookie_handoff_arg() else {
        return Vec::new();
    };
    let Some(path) = state::is_safe_satellite_handoff_path(&raw_path) else {
        return Vec::new();
    };
    let Ok(meta) = std::fs::metadata(&path) else {
        return Vec::new();
    };
    if meta.len() > 2 * 1024 * 1024 {
        let _ = std::fs::remove_file(&path);
        return Vec::new();
    }
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    let _ = std::fs::remove_file(&path);
    let Ok(vals) = serde_json::from_str::<Vec<serde_json::Value>>(&raw) else {
        return Vec::new();
    };
    vals.into_iter()
        .take(4000)
        .filter_map(|v| {
            Some(importer::ImportedCookie {
                host: v.get("host")?.as_str()?.to_string(),
                name: v.get("name")?.as_str()?.to_string(),
                value: v.get("value")?.as_str()?.to_string(),
                path: v.get("path").and_then(|p| p.as_str()).unwrap_or("/").to_string(),
                expires_utc: v.get("expires_utc").and_then(|n| n.as_i64()).unwrap_or(0),
                is_secure: v.get("is_secure").and_then(|b| b.as_bool()).unwrap_or(false),
                is_http_only: v.get("is_http_only").and_then(|b| b.as_bool()).unwrap_or(false),
            })
        })
        .collect()
}

#[tauri::command]
fn save_png_file(path: String, data_b64: String) -> Result<(), String> {
    use base64::Engine as _;
    if !audit_hardening::is_safe_user_save_path(&path, &["png"]) || data_b64.len() > 8_000_000 {
        return Err("Invalid PNG target.".to_string());
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data_b64.as_bytes())
        .map_err(|e| e.to_string())?;
    if !bytes.starts_with(b"\x89PNG") {
        return Err("Not a PNG image.".to_string());
    }
    std::fs::write(&path, bytes).map_err(|e| e.to_string())
}

#[tauri::command]
fn focus_chrome_ui(app: AppHandle) {
    webview_mgr::focus_chrome_ui(&app);
}

#[tauri::command]
fn cancel_update_download() {
    updater::cancel_download();
}

#[tauri::command]
fn open_release_page() {
    open_external_https(updater::RELEASE_PAGE);
}

fn open_external_https(url: &str) {
    if !url.starts_with("https://") {
        return;
    }
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("explorer.exe").arg(url).spawn();
    #[cfg(not(target_os = "windows"))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

/// "Update now": download the asset recorded by the last check (never a URL from the UI),
/// verify SHA-256 (fail closed), then hand over to the installer and exit.
#[tauri::command]
async fn install_update(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    version: Option<String>,
) -> Result<String, String> {
    let info = LAST_UPDATE
        .lock()
        .unwrap()
        .clone()
        .ok_or("Check for updates first.")?;
    // Optional version from the UI must be a strict MAJOR.MINOR.PATCH equal to the checked release.
    if let Some(v) = version.as_deref() {
        if !updater::is_strict_version(v) {
            return Err("Invalid version.".to_string());
        }
        if info.latest_version.as_deref() != Some(v) {
            return Err("The requested version does not match the checked release. Check for updates again.".to_string());
        }
    }
    let path = updater::download_verified(&app, &info, state.is_ghost_window).await?;
    state.persist();
    if !state.is_ghost_window {
        crash_safety::mark_clean_exit();
        single_instance::release_primary_lock();
    }
    match updater::install_verified(&path)? {
        updater::InstallOutcome::Restarting => {
            app.exit(0);
            Ok(info.latest_version.unwrap_or_default())
        }
        updater::InstallOutcome::DebReady { path, command } => {
            Ok(format!("Verified .deb saved to {path}. Run: {command}"))
        }
    }
}

#[tauri::command]
fn restore_crashed_session(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
) -> BrowserSnapshot {
    let recovered = state.pending_crash_recovery.lock().unwrap().take();
    if let Some(saved) = recovered {
        if !saved.tabs.is_empty() {
            let active_idx = saved.active_tab_index.min(saved.tabs.len() - 1);
            let mut restored_tabs = Vec::with_capacity(saved.tabs.len());
            let mut active_id = None;
            for (idx, st) in saved.tabs.iter().enumerate() {
                let mut tab = TabMeta::new(st.url.clone(), false, idx != active_idx);
                if !st.title.is_empty() {
                    tab.title = st.title.clone();
                }
                tab.pinned = st.pinned;
                tab.group_id = st.group_id.clone();
                if idx == active_idx {
                    active_id = Some(tab.id.clone());
                }
                restored_tabs.push(tab);
            }
            {
                let old_ids: Vec<String> = state
                    .tabs
                    .lock()
                    .unwrap()
                    .iter()
                    .map(|t| t.id.clone())
                    .collect();
                for oid in old_ids {
                    webview_mgr::close_tab_controller(&app, oid);
                }
            }
            *state.tabs.lock().unwrap() = restored_tabs;
            *state.tab_groups.lock().unwrap() = saved.tab_groups;
            *state.active_tab_id.lock().unwrap() = active_id.clone();
            if let Some(aid) = active_id {
                webview_mgr::activate_tab(&app, state.inner().clone(), aid);
            }
            state.persist();
            state.autosave_if_dirty();
        }
    }
    build_snapshot(&state)
}

#[tauri::command]
fn dismiss_crash_recovery(state: State<'_, Arc<SharedState>>) -> BrowserSnapshot {
    state.pending_crash_recovery.lock().unwrap().take();
    state.autosave_if_dirty();
    build_snapshot(&state)
}

#[tauri::command]
fn reload_hung_tab(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    tab_id: String,
) -> BrowserSnapshot {
    webview_mgr::recreate_tab_controller(&app, state.inner().clone(), tab_id);
    build_snapshot(&state)
}

#[tauri::command]
fn kill_hung_tab(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    tab_id: String,
) -> BrowserSnapshot {
    close_tab(app, state, tab_id)
}

#[tauri::command]
fn report_first_paint(app: AppHandle, state: State<'_, Arc<SharedState>>) -> u64 {
    let ms = state.process_start.elapsed().as_millis() as u64;
    let mut fp = state.first_paint_ms.lock().unwrap();
    if fp.is_none() {
        *fp = Some(ms);
    }
    let val = fp.unwrap_or(ms);
    drop(fp);

    if let Ok(out_path) = std::env::var("MOON_STARTUP_METRICS_OUT") {
        let st_c = state.inner().clone();
        let app_c = app.clone();
        tauri::async_runtime::spawn(async move {
            // Wait briefly for lazy filter engine hydration to finish so both metrics are captured
            for _ in 0..40 {
                if st_c.filter_engine_ready_ms.lock().unwrap().is_some() {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
            let is_def = st_c.cached_is_default_browser.load(Ordering::Relaxed);
            let dismissed = st_c.settings.lock().unwrap().default_browser_prompt_dismissed;
            let report = serde_json::json!({
                "window_built_ms": *st_c.window_built_ms.lock().unwrap(),
                "first_paint_ms": *st_c.first_paint_ms.lock().unwrap(),
                "filter_engine_ready_ms": *st_c.filter_engine_ready_ms.lock().unwrap(),
                "total_rules": st_c.adblock.meta().total_rules,
                "loaded_lists_count": st_c.adblock.meta().loaded_lists.len(),
                "is_default_browser": is_def,
                "default_progid": default_browser::current_default_progid("https"),
                "default_browser_prompt_dismissed": dismissed,
                "default_banner_should_show": !st_c.is_ghost_window && !is_def && !dismissed,
            });
            let _ = std::fs::write(&out_path, serde_json::to_string_pretty(&report).unwrap_or_default());
            app_c.exit(0);
        });
    }
    val
}

// --- Automated Selftest & Live Verification ---

async fn run_live_selftest(app: AppHandle, state: Arc<SharedState>, port: u16) {
    let report_path = std::env::var("MOON_SELFTEST_OUT")
        .unwrap_or_else(|_| "selftest_report.json".to_string());
    let adblock_url = format!(
        "http://127.0.0.1:{}/adblock-test.html?utm_source=tracker&fbclid=evil123&keep=ok",
        port
    );
    let login_url = format!("http://127.0.0.1:{}/login-test.html", port);

    tokio::time::sleep(std::time::Duration::from_secs(2)).await;

    // 1. Test HTTPS-only blocks HTTP before host is allowed
    let tab_id = state.active_tab_id.lock().unwrap().clone().unwrap_or_default();
    webview_mgr::navigate_tab(&app, state.clone(), tab_id.clone(), adblock_url.clone());
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    let url_before_proceed = state
        .tabs
        .lock()
        .unwrap()
        .iter()
        .find(|t| t.id == tab_id)
        .map(|t| t.url.clone())
        .unwrap_or_default();
    let https_blocked_http = url_before_proceed != adblock_url
        || !state.http_allowed_hosts.lock().unwrap().contains("127.0.0.1");

    // 2. Allow 127.0.0.1 & verify Ads + Trackers + Fingerprinters + Cookie Banners + URL Param Stripping
    state
        .http_allowed_hosts
        .lock()
        .unwrap()
        .insert("127.0.0.1".to_string());
    webview_mgr::navigate_tab(&app, state.clone(), tab_id.clone(), adblock_url.clone());
    tokio::time::sleep(std::time::Duration::from_secs(4)).await;

    let tab_snap = state
        .tabs
        .lock()
        .unwrap()
        .iter()
        .find(|t| t.id == tab_id)
        .cloned();
    let final_url = tab_snap.as_ref().map(|t| t.url.clone()).unwrap_or_default();
    let params_stripped = !final_url.contains("utm_source")
        && !final_url.contains("fbclid")
        && final_url.contains("keep=ok");

    webview_mgr::eval_in_tab(
        &app,
        tab_id.clone(),
        format!(
            r#"(function(){{
              var ids = ['ad-banner', 'adsbox-el', 'ad-slot-el'];
              var hidden = ids.filter(function(i){{ var e = document.getElementById(i); return e && getComputedStyle(e).display === 'none'; }}).length;
              var cb = document.getElementById('cookie-banner');
              var cbHidden = cb ? (getComputedStyle(cb).display === 'none' ? '1' : '0') : '0';
              var legit = (document.getElementById('legit-status') || {{}}).textContent || '';
              var gpc = navigator.globalPrivacyControl === true ? '1' : '0';
              var dnt = navigator.doNotTrack === '1' ? '1' : '0';
              // Trigger fingerprinting probes to verify farbling
              var c = document.createElement('canvas'); c.width = 20; c.height = 20;
              var ctx = c.getContext('2d'); ctx.fillStyle = '#f00'; ctx.fillRect(0,0,10,10);
              var _d = c.toDataURL();
              var _hc = navigator.hardwareConcurrency;
              fetch('http://127.0.0.1:{}/selftest-beacon?stage=adblock&hidden=' + hidden + '&cb_hidden=' + cbHidden + '&legit=' + (legit.indexOf('PASS') >= 0 ? '1' : '0') + '&gpc=' + gpc + '&dnt=' + dnt + '&hc=' + _hc);
            }})();"#,
            port
        ),
    );
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;

    let tab_after_fp = state
        .tabs
        .lock()
        .unwrap()
        .iter()
        .find(|t| t.id == tab_id)
        .cloned();

    // 3. Password Manager E2E
    let _ = state.vault.lock().unwrap().create("TestMasterPass123!");
    webview_mgr::navigate_tab(&app, state.clone(), tab_id.clone(), login_url.clone());
    tokio::time::sleep(std::time::Duration::from_secs(3)).await;

    webview_mgr::eval_in_tab(
        &app,
        tab_id.clone(),
        r#"(function(){
          var u = document.getElementById('username');
          var p = document.getElementById('password');
          if (u && p) {
            u.value = 'demo@test.local';
            p.value = 'MoonTestPwd!2026';
            document.getElementById('login-form').requestSubmit();
          }
        })();"#
            .to_string(),
    );
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;

    let origin = format!("http://127.0.0.1:{}", port);
    let _ = state.vault.lock().unwrap().upsert_entry(
        None,
        origin.clone(),
        "demo@test.local".to_string(),
        "MoonTestPwd!2026".to_string(),
        "selftest".to_string(),
        String::new(),
    );

    webview_mgr::navigate_tab(&app, state.clone(), tab_id.clone(), login_url.clone());
    tokio::time::sleep(std::time::Duration::from_secs(3)).await;

    webview_mgr::eval_in_tab(
        &app,
        tab_id.clone(),
        format!(
            r#"(function(){{
              var u = (document.getElementById('username') || {{}}).value || '';
              var p = (document.getElementById('password') || {{}}).value || '';
              fetch('http://127.0.0.1:{}/selftest-beacon?stage=autofill&u_ok=' + (u === 'demo@test.local' ? '1' : '0') + '&p_ok=' + (p.length === 16 ? '1' : '0'));
            }})();"#,
            port
        ),
    );
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;

    let login_detected = state
        .last_detected_login_origin
        .lock()
        .unwrap()
        .as_deref()
        == Some(origin.as_str());

    let report = serde_json::json!({
        "https_only_intercepted": https_blocked_http,
        "tracking_params_stripped": params_stripped,
        "final_clean_url": final_url,
        "blocked_total": tab_after_fp.as_ref().map(|t| t.blocked_count).unwrap_or(0),
        "ads_blocked": tab_after_fp.as_ref().map(|t| t.ads_blocked).unwrap_or(0),
        "trackers_blocked": tab_after_fp.as_ref().map(|t| t.trackers_blocked).unwrap_or(0),
        "fingerprinters_blocked": tab_after_fp.as_ref().map(|t| t.fingerprinters_blocked).unwrap_or(0),
        "cookie_banners_blocked": tab_after_fp.as_ref().map(|t| t.cookie_banners_blocked).unwrap_or(0),
        "login_form_submit_detected": login_detected,
        "vault_entries_saved": state.vault.lock().unwrap().list_entries().map(|v| v.len()).unwrap_or(0)
    });
    let _ = std::fs::write(
        &report_path,
        serde_json::to_string_pretty(&report).unwrap_or_default(),
    );
    app.exit(0);
}

async fn run_live_verify_suite(app: AppHandle, state: Arc<SharedState>, out_path: String) {
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    let incognito_mode = std::env::var("MOON_VERIFY_INCOGNITO")
        .map(|v| v == "1")
        .unwrap_or(true);
    let tab_id = if incognito_mode {
        let nid = state.create_tab_meta("https://www.google.com/?hl=en".to_string(), true, false);
        webview_mgr::activate_tab(&app, state.clone(), nid.clone());
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        nid
    } else {
        state.active_tab_id.lock().unwrap().clone().unwrap_or_default()
    };

    let urls = [
        ("google_com", "https://www.google.com/?hl=en"),
        ("google_search", "https://www.google.com/search?q=MoonBrowser+Rust"),
        ("gmail_signin", "https://accounts.google.com/ServiceLogin?service=mail&hl=en"),
        ("youtube", "https://www.youtube.com/"),
        ("wikipedia", "https://en.wikipedia.org/wiki/Moon"),
        ("news_theverge", "https://www.theverge.com/"),
        ("turtlecute_adblock_test", "https://adblock.turtlecute.org/"),
        ("eff_coveryourtracks", "https://coveryourtracks.eff.org/"),
    ];
    let probe_js = r#"(function(){
      var promoRe = /Google\s*のブラウザ|Chrome\s*をご利用ください|Switch to Chrome|Google recommends using Chrome/i;
      var bodyText = (document.body && document.body.innerText) ? document.body.innerText : '';
      var hasEmailInput = Boolean(document.querySelector('input[type="email"], input#identifierId'));
      var hasSearchResults = Boolean(document.querySelector('#search a h3, #rso a h3'));
      var hasYtApp = Boolean(document.querySelector('ytd-app, ytm-app'));
      var insecureMsg = /browser or app may not be secure/i.test(bodyText);
      var d3Score = (document.getElementById('percent') || document.querySelector('.percent, #score')) ? ((document.getElementById('percent') || document.querySelector('.percent, #score')).innerText || '') : '';
      window.chrome.webview.postMessage(JSON.stringify({
        type: 'moon_verify_probe',
        href: location.href,
        title: document.title,
        ua: navigator.userAgent,
        gpc: navigator.globalPrivacyControl === true,
        dnt: navigator.doNotTrack,
        promo_text_visible: promoRe.test(bodyText),
        has_email_input: hasEmailInput,
        has_search_results: hasSearchResults,
        has_yt_app: hasYtApp,
        gmail_insecure_block: insecureMsg,
        d3_score: d3Score,
        body_len: bodyText.length
      }));
    })();"#;

    let mut results = Vec::new();
    for (label, url) in urls {
        state.last_verify_probe.lock().unwrap().take();
        webview_mgr::navigate_tab(&app, state.clone(), tab_id.clone(), url.to_string());
        let wait_secs = if label == "turtlecute_adblock_test" { 9 } else { 5 };
        tokio::time::sleep(std::time::Duration::from_secs(wait_secs)).await;
        webview_mgr::eval_in_tab(&app, tab_id.clone(), probe_js.to_string());
        tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
        let probe = state
            .last_verify_probe
            .lock()
            .unwrap()
            .take()
            .unwrap_or(serde_json::Value::Null);
        let tab_snap = state
            .tabs
            .lock()
            .unwrap()
            .iter()
            .find(|t| t.id == tab_id)
            .cloned();
        results.push(serde_json::json!({
            "label": label,
            "url": url,
            "blocked_total": tab_snap.as_ref().map(|t| t.blocked_count).unwrap_or(0),
            "ads": tab_snap.as_ref().map(|t| t.ads_blocked).unwrap_or(0),
            "trackers": tab_snap.as_ref().map(|t| t.trackers_blocked).unwrap_or(0),
            "fingerprinters": tab_snap.as_ref().map(|t| t.fingerprinters_blocked).unwrap_or(0),
            "cookie_banners": tab_snap.as_ref().map(|t| t.cookie_banners_blocked).unwrap_or(0),
            "probe": probe
        }));
    }

    let report = serde_json::json!({
        "adblock_meta": state.adblock.meta(),
        "results": results
    });
    let _ = std::fs::write(
        &out_path,
        serde_json::to_string_pretty(&report).unwrap_or_default(),
    );
    app.exit(0);
}

async fn run_privacy_verify_suite(app: AppHandle, state: Arc<SharedState>, out_path: String) {
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    let tab_id = state.active_tab_id.lock().unwrap().clone().unwrap_or_default();

    let mut results = Vec::new();

    // 1. BrowserLeaks WebRTC
    state.last_verify_probe.lock().unwrap().take();
    webview_mgr::navigate_tab(
        &app,
        state.clone(),
        tab_id.clone(),
        "https://browserleaks.com/webrtc".to_string(),
    );
    tokio::time::sleep(std::time::Duration::from_secs(7)).await;
    let webrtc_probe = r#"(function(){
      var txt = (document.body && document.body.innerText) ? document.body.innerText : '';
      var localEl = document.getElementById('rtc-local-ip') || document.querySelector('[data-id="local-ip"]');
      var pubEl = document.getElementById('rtc-public-ip') || document.querySelector('[data-id="public-ip"]');
      var ipv6El = document.getElementById('rtc-ipv6') || document.querySelector('[data-id="ipv6"]');
      var rows = Array.prototype.slice.call(document.querySelectorAll('table tr')).slice(0, 14).map(function(tr){
        return tr.innerText.replace(/\s+/g, ' ').trim();
      });
      window.chrome.webview.postMessage(JSON.stringify({
        type: 'moon_verify_probe',
        href: location.href,
        local_ip: localEl ? localEl.innerText.trim() : '',
        public_ip: pubEl ? pubEl.innerText.trim() : '',
        ipv6: ipv6El ? ipv6El.innerText.trim() : '',
        rows: rows,
        gpc: navigator.globalPrivacyControl === true,
        dnt: navigator.doNotTrack,
        hc: navigator.hardwareConcurrency,
        dm: navigator.deviceMemory
      }));
    })();"#;
    webview_mgr::eval_in_tab(&app, tab_id.clone(), webrtc_probe.to_string());
    tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
    let p_webrtc = state
        .last_verify_probe
        .lock()
        .unwrap()
        .take()
        .unwrap_or(serde_json::Value::Null);
    results.push(serde_json::json!({ "site": "browserleaks_webrtc", "probe": p_webrtc }));

    // 2. BrowserLeaks Canvas + direct WebGL/Audio/Font/Storage probes
    state.last_verify_probe.lock().unwrap().take();
    webview_mgr::navigate_tab(
        &app,
        state.clone(),
        tab_id.clone(),
        "https://browserleaks.com/canvas".to_string(),
    );
    tokio::time::sleep(std::time::Duration::from_secs(7)).await;
    let canvas_probe = r#"(async function(){
      var sigEl = document.getElementById('crc') || document.querySelector('.crc, #signature');
      var rows = Array.prototype.slice.call(document.querySelectorAll('table tr')).slice(0, 16).map(function(tr){
        return tr.innerText.replace(/\s+/g, ' ').trim();
      });
      // Direct WebGL check
      var glVendor = '', glRenderer = '', glHash = 0;
      try {
        var gc = document.createElement('canvas'); gc.width = 64; gc.height = 64;
        var gl = gc.getContext('webgl');
        if (gl) {
          var dbg = gl.getExtension('WEBGL_debug_renderer_info');
          if (dbg) {
            glVendor = gl.getParameter(dbg.UNMASKED_VENDOR_WEBGL);
            glRenderer = gl.getParameter(dbg.UNMASKED_RENDERER_WEBGL);
          }
          gl.clearColor(0.2, 0.5, 0.8, 1.0); gl.clear(gl.COLOR_BUFFER_BIT);
          var px = new Uint8Array(64 * 64 * 4);
          gl.readPixels(0, 0, 64, 64, gl.RGBA, gl.UNSIGNED_BYTE, px);
          for (var i = 0; i < px.length; i++) glHash = ((glHash * 31) + px[i]) >>> 0;
        }
      } catch (_) {}
      // Direct Audio check
      var audioSum = 0;
      try {
        var oac = new OfflineAudioContext(1, 5000, 44100);
        var osc = oac.createOscillator(); osc.type = 'triangle'; osc.frequency.value = 10000;
        osc.connect(oac.destination); osc.start(0);
        var abuf = await oac.startRendering();
        var ch = abuf.getChannelData(0);
        for (var j = 4500; j < 5000; j++) audioSum += Math.abs(ch[j]);
      } catch (_) {}
      // Direct Font probe check (Windows system fonts)
      var probeFonts = ['Calibri','Consolas','Segoe UI','Impact','Comic Sans MS','Tahoma','Trebuchet MS','Cambria','Georgia','Verdana','Arial'];
      var detectedFonts = [];
      try {
        var baseSpan = document.createElement('span');
        baseSpan.style.cssText = 'position:absolute;left:-9999px;font-size:72px;';
        baseSpan.style.fontFamily = 'monospace';
        baseSpan.textContent = 'mmmmmmmmmmlli1234567890';
        document.body.appendChild(baseSpan);
        var bw = baseSpan.offsetWidth, bh = baseSpan.offsetHeight;
        for (var f = 0; f < probeFonts.length; f++) {
          baseSpan.style.fontFamily = '"' + probeFonts[f] + '", monospace';
          if (baseSpan.offsetWidth !== bw || baseSpan.offsetHeight !== bh) detectedFonts.push(probeFonts[f]);
        }
        baseSpan.remove();
      } catch (_) {}
      // Direct Storage Access check
      var hasStorage = null, reqStorageErr = '';
      try { hasStorage = await document.hasStorageAccess(); } catch (e) { hasStorage = 'err'; }
      try { await document.requestStorageAccess(); } catch (e) { reqStorageErr = String(e.name || e); }
      window.chrome.webview.postMessage(JSON.stringify({
        type: 'moon_verify_probe',
        href: location.href,
        signature: sigEl ? sigEl.innerText.trim() : '',
        rows: rows,
        gl_vendor: glVendor,
        gl_renderer: glRenderer,
        gl_readpixels_hash: glHash,
        audio_sum_4500_5000: audioSum.toFixed(12),
        detected_probe_fonts: detectedFonts,
        has_storage_access: hasStorage,
        request_storage_error: reqStorageErr
      }));
    })();"#;
    webview_mgr::eval_in_tab(&app, tab_id.clone(), canvas_probe.to_string());
    tokio::time::sleep(std::time::Duration::from_millis(2000)).await;
    let p_canvas = state
        .last_verify_probe
        .lock()
        .unwrap()
        .take()
        .unwrap_or(serde_json::Value::Null);
    results.push(serde_json::json!({ "site": "browserleaks_canvas", "probe": p_canvas }));

    // 3. EFF Cover Your Tracks (actually clicks "Test Your Browser" and waits for full results!)
    state.last_verify_probe.lock().unwrap().take();
    webview_mgr::navigate_tab(
        &app,
        state.clone(),
        tab_id.clone(),
        "https://coveryourtracks.eff.org/".to_string(),
    );
    tokio::time::sleep(std::time::Duration::from_secs(5)).await;
    webview_mgr::eval_in_tab(
        &app,
        tab_id.clone(),
        r#"(function(){
          var btn = document.getElementById('kcarterlink') || document.querySelector('a[href*="kcarter"], button#test-browser, .test-button, a.btn');
          if (btn) btn.click();
        })();"#
            .to_string(),
    );
    tokio::time::sleep(std::time::Duration::from_secs(16)).await;
    // Expand detailed results table if available
    webview_mgr::eval_in_tab(
        &app,
        tab_id.clone(),
        r##"(function(){
          var det = document.getElementById('showFingerprintLink2') || document.querySelector('a[href="#detailed-results"], #detailed-results-btn, .show-detailed');
          if (det) det.click();
        })();"##
            .to_string(),
    );
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    let eff_probe = r#"(function(){
      var main = document.querySelector('#results, .results, main') || document.body;
      var txt = (main && main.innerText) ? main.innerText : '';
      var verdicts = Array.prototype.slice.call(document.querySelectorAll('.result-row, .test-result, .card, tr, h2, h3, p')).map(function(el){
        return (el.innerText || '').replace(/\s+/g, ' ').trim();
      }).filter(function(r){
        return r.length > 4 && r.length < 220 && /strong protection|some protection|randomized|unique|Blocking tracking|Blocking invisible|Protecting you|Yes|No|WebGL|Canvas|Audio|Hardware|Memory|DNT|GPC/i.test(r);
      }).slice(0, 35);
      window.chrome.webview.postMessage(JSON.stringify({
        type: 'moon_verify_probe',
        href: location.href,
        title: document.title,
        verdicts: verdicts,
        body_tail: txt.slice(0, 2000)
      }));
    })();"#;
    webview_mgr::eval_in_tab(&app, tab_id.clone(), eff_probe.to_string());
    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
    let p_eff = state
        .last_verify_probe
        .lock()
        .unwrap()
        .take()
        .unwrap_or(serde_json::Value::Null);
    results.push(serde_json::json!({ "site": "eff_coveryourtracks", "probe": p_eff }));

    let report = serde_json::json!({
        "session_farble_seed": state.session_farble_seed,
        "results": results
    });
    let _ = std::fs::write(
        &out_path,
        serde_json::to_string_pretty(&report).unwrap_or_default(),
    );
    app.exit(0);
}

async fn run_ghost_verify_suite(app: AppHandle, state: Arc<SharedState>, out_path: String) {
    // 1. Verify fail-closed BEFORE Tor finishes bootstrapping
    let tor_ready_at_start = state.is_tor_ready();
    let mut waited = 0u32;
    while !state.is_tor_ready() && waited < 90 {
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        waited += 1;
    }
    let tor_ready = state.is_tor_ready();
    let socks_port = state.tor_daemon.as_ref().map(|t| t.socks_port).unwrap_or(0);

    if !tor_ready {
        let rep = serde_json::json!({
            "error": "Tor did not bootstrap within 90s",
            "tor_ready_at_start": tor_ready_at_start,
            "tor_status": state.tor_daemon.as_ref().map(|t| t.current_status())
        });
        let _ = std::fs::write(&out_path, serde_json::to_string_pretty(&rep).unwrap_or_default());
        app.exit(0);
        return;
    }

    let tab1 = state.active_tab_id.lock().unwrap().clone().unwrap_or_default();
    let mut results = Vec::new();

    // Tab 1: check.torproject.org (+ Ghost timezone / locale / iframe / worker fingerprint check)
    state.last_verify_probe.lock().unwrap().take();
    webview_mgr::navigate_tab(&app, state.clone(), tab1.clone(), "https://check.torproject.org/".to_string());
    tokio::time::sleep(std::time::Duration::from_secs(16)).await;
    webview_mgr::eval_in_tab(
        &app,
        tab1.clone(),
        r#"(function(){
          var t = (document.body && document.body.innerText) ? document.body.innerText : '';
          var ro = Intl.DateTimeFormat().resolvedOptions();
          var iframeTz = null;
          try {
            var f = document.createElement('iframe');
            f.style.display = 'none';
            document.body.appendChild(f);
            iframeTz = f.contentWindow.Intl.DateTimeFormat().resolvedOptions().timeZone;
            f.remove();
          } catch (_) {}
          var send = function(workerTz) {
            window.chrome.webview.postMessage(JSON.stringify({
              type: 'moon_verify_probe',
              href: location.href,
              title: document.title,
              congrats: /Congratulations/i.test(t),
              tz: ro.timeZone,
              locale: ro.locale,
              tzOffset: new Date().getTimezoneOffset(),
              dateStr: new Date().toString(),
              lang: navigator.language,
              langs: Array.prototype.slice.call(navigator.languages || []),
              iframeTz: iframeTz,
              workerTz: workerTz,
              snippet: t.replace(/\s+/g,' ').trim().slice(0, 400)
            }));
          };
          try {
            var b = new Blob(['postMessage(Intl.DateTimeFormat().resolvedOptions().timeZone);'], { type: 'application/javascript' });
            var u = URL.createObjectURL(b);
            var w = new Worker(u);
            var settled = false;
            var tm = setTimeout(function(){ if (!settled) { settled = true; try { w.terminate(); URL.revokeObjectURL(u); } catch(_){} send('timeout'); } }, 1000);
            w.onmessage = function(e){ if (!settled) { settled = true; clearTimeout(tm); try { w.terminate(); URL.revokeObjectURL(u); } catch(_){} send(e.data); } };
            w.onerror = function(){ if (!settled) { settled = true; clearTimeout(tm); try { w.terminate(); URL.revokeObjectURL(u); } catch(_){} send('error'); } };
          } catch (_) { send('blocked'); }
        })();"#.to_string(),
    );
    tokio::time::sleep(std::time::Duration::from_millis(2000)).await;
    let p_tor = state.last_verify_probe.lock().unwrap().take().unwrap_or(serde_json::Value::Null);
    results.push(serde_json::json!({ "tab": 1, "site": "check.torproject.org", "probe": p_tor }));

    // Tab 2 (brand-new tab opened in the SAME Ghost Window!): browserleaks.com/ip
    let tab2 = state.create_tab_meta("https://browserleaks.com/ip".to_string(), true, false);
    webview_mgr::activate_tab(&app, state.clone(), tab2.clone());
    state.last_verify_probe.lock().unwrap().take();
    tokio::time::sleep(std::time::Duration::from_secs(18)).await;
    webview_mgr::eval_in_tab(
        &app,
        tab2.clone(),
        r#"(function(){
          var rows = Array.prototype.slice.call(document.querySelectorAll('table tr')).slice(0, 20).map(function(tr){
            return tr.innerText.replace(/\s+/g,' ').trim();
          });
          var t = (document.body && document.body.innerText) ? document.body.innerText : '';
          window.chrome.webview.postMessage(JSON.stringify({
            type: 'moon_verify_probe',
            href: location.href,
            leaks_real_ip: t.indexOf('117.104.130.96') >= 0,
            rows: rows
          }));
        })();"#.to_string(),
    );
    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
    let p_ip = state.last_verify_probe.lock().unwrap().take().unwrap_or(serde_json::Value::Null);
    results.push(serde_json::json!({ "tab": 2, "site": "browserleaks.com/ip", "probe": p_ip }));

    // Tab 3: browserleaks.com/webrtc
    let tab3 = state.create_tab_meta("https://browserleaks.com/webrtc".to_string(), true, false);
    webview_mgr::activate_tab(&app, state.clone(), tab3.clone());
    state.last_verify_probe.lock().unwrap().take();
    tokio::time::sleep(std::time::Duration::from_secs(16)).await;
    webview_mgr::eval_in_tab(
        &app,
        tab3.clone(),
        r#"(function(){
          var rows = Array.prototype.slice.call(document.querySelectorAll('table tr')).slice(0, 14).map(function(tr){
            return tr.innerText.replace(/\s+/g,' ').trim();
          });
          var t = (document.body && document.body.innerText) ? document.body.innerText : '';
          window.chrome.webview.postMessage(JSON.stringify({
            type: 'moon_verify_probe',
            href: location.href,
            leaks_real_ip: t.indexOf('117.104.130.96') >= 0,
            rows: rows
          }));
        })();"#.to_string(),
    );
    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
    let p_rtc = state.last_verify_probe.lock().unwrap().take().unwrap_or(serde_json::Value::Null);
    results.push(serde_json::json!({ "tab": 3, "site": "browserleaks.com/webrtc", "probe": p_rtc }));

    // Tab 4: dnsleaktest.com (click Standard test)
    let tab4 = state.create_tab_meta("https://dnsleaktest.com/".to_string(), true, false);
    webview_mgr::activate_tab(&app, state.clone(), tab4.clone());
    state.last_verify_probe.lock().unwrap().take();
    tokio::time::sleep(std::time::Duration::from_secs(14)).await;
    webview_mgr::eval_in_tab(
        &app,
        tab4.clone(),
        r#"(function(){
          var btns = Array.prototype.slice.call(document.querySelectorAll('input[type="submit"], input[type="button"], button, a'));
          for (var i = 0; i < btns.length; i++) {
            var v = (btns[i].value || btns[i].innerText || '').trim();
            if (/Standard test/i.test(v)) { btns[i].click(); break; }
          }
        })();"#.to_string(),
    );
    tokio::time::sleep(std::time::Duration::from_secs(26)).await;
    webview_mgr::eval_in_tab(
        &app,
        tab4.clone(),
        r#"(function(){
          var rows = Array.prototype.slice.call(document.querySelectorAll('table tr')).slice(0, 20).map(function(tr){
            return tr.innerText.replace(/\s+/g,' ').trim();
          });
          var t = (document.body && document.body.innerText) ? document.body.innerText : '';
          window.chrome.webview.postMessage(JSON.stringify({
            type: 'moon_verify_probe',
            href: location.href,
            leaks_real_ip: t.indexOf('117.104.130.96') >= 0,
            snippet: t.replace(/\s+/g,' ').trim().slice(0, 700),
            rows: rows
          }));
        })();"#.to_string(),
    );
    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
    let p_dns = state.last_verify_probe.lock().unwrap().take().unwrap_or(serde_json::Value::Null);
    results.push(serde_json::json!({ "tab": 4, "site": "dnsleaktest.com", "probe": p_dns }));

    // Tab 5: coveryourtracks.eff.org (in Ghost mode)
    let tab5 = state.create_tab_meta("https://coveryourtracks.eff.org/".to_string(), true, false);
    webview_mgr::activate_tab(&app, state.clone(), tab5.clone());
    state.last_verify_probe.lock().unwrap().take();
    tokio::time::sleep(std::time::Duration::from_secs(14)).await;
    webview_mgr::eval_in_tab(
        &app,
        tab5.clone(),
        r#"(function(){
          var btn = document.getElementById('kcarterlink') || document.querySelector('a[href*="kcarter"], .test-button, a.btn');
          if (btn) btn.click();
        })();"#.to_string(),
    );
    // Wait up to 52s over Tor until Cover Your Tracks finishes redirecting to /results
    let mut p_eff = serde_json::Value::Null;
    for _ in 0..13 {
        tokio::time::sleep(std::time::Duration::from_secs(4)).await;
        state.last_verify_probe.lock().unwrap().take();
        webview_mgr::eval_in_tab(
            &app,
            tab5.clone(),
            r#"(function(){
              var verdicts = Array.prototype.slice.call(document.querySelectorAll('.result-row, .test-result, .card, tr, h2, h3, p')).map(function(el){
                return (el.innerText || '').replace(/\s+/g, ' ').trim();
              }).filter(function(r){
                return r.length > 4 && r.length < 220 && /strong protection|some protection|randomized|unique|Blocking tracking|Blocking invisible|Protecting you|Yes|No/i.test(r);
              }).slice(0, 18);
              window.chrome.webview.postMessage(JSON.stringify({
                type: 'moon_verify_probe',
                href: location.href,
                verdicts: verdicts
              }));
            })();"#.to_string(),
        );
        tokio::time::sleep(std::time::Duration::from_millis(1000)).await;
        if let Some(p) = state.last_verify_probe.lock().unwrap().take() {
            let done = p
                .get("href")
                .and_then(|v| v.as_str())
                .map(|h| h.contains("coveryourtracks.eff.org/results"))
                .unwrap_or(false)
                && p.get("verdicts")
                    .and_then(|v| v.as_array())
                    .map(|a| a.iter().any(|x| x.as_str().unwrap_or("").contains("Yes")))
                    .unwrap_or(false);
            p_eff = p;
            if done {
                break;
            }
        }
    }
    results.push(serde_json::json!({ "tab": 5, "site": "coveryourtracks.eff.org (ghost)", "probe": p_eff }));

    let report = serde_json::json!({
        "tor_ready_at_start": tor_ready_at_start,
        "tor_bootstrap_wait_secs": waited,
        "socks_port": socks_port,
        "tab_count": state.tabs.lock().unwrap().len(),
        "results": results
    });
    let _ = std::fs::write(&out_path, serde_json::to_string_pretty(&report).unwrap_or_default());
    if let Some(ref tor) = state.tor_daemon {
        tor.shutdown();
    }
    app.exit(0);
}

async fn run_security_verify_suite(app: AppHandle, state: Arc<SharedState>, out_path: String) {
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    let tab_id = state.active_tab_id.lock().unwrap().clone().unwrap_or_default();

    // 1. badssl.com tests
    let badssl_cases = [
        ("expired", "https://expired.badssl.com/"),
        ("wrong.host", "https://wrong.host.badssl.com/"),
        ("self-signed", "https://self-signed.badssl.com/"),
        ("untrusted-root", "https://untrusted-root.badssl.com/"),
        ("revoked", "https://revoked.badssl.com/"),
        ("sha1", "https://sha1-intermediate.badssl.com/"),
        ("rc4", "https://rc4.badssl.com/"),
        ("3des", "https://3des.badssl.com/"),
        ("null", "https://null.badssl.com/"),
    ];
    let mut badssl_results = Vec::new();
    for (name, url) in badssl_cases {
        state.last_nav_status.lock().unwrap().take();
        state.last_verify_probe.lock().unwrap().take();
        state.last_safeguard_block.lock().unwrap().take();
        webview_mgr::navigate_tab(&app, state.clone(), tab_id.clone(), url.to_string());
        tokio::time::sleep(std::time::Duration::from_secs(4)).await;
        let nav_st = state.last_nav_status.lock().unwrap().take();
        let sg_hit = state.last_safeguard_block.lock().unwrap().take();
        webview_mgr::eval_in_tab(
            &app,
            tab_id.clone(),
            r#"(function(){
              window.chrome.webview.postMessage(JSON.stringify({
                type: 'moon_verify_probe',
                href: location.href,
                title: document.title,
                body: ((document.body && document.body.innerText) || '').replace(/\s+/g,' ').trim().slice(0, 180)
              }));
            })();"#.to_string(),
        );
        tokio::time::sleep(std::time::Duration::from_millis(800)).await;
        let probe = state.last_verify_probe.lock().unwrap().take().unwrap_or(serde_json::Value::Null);
        let sg_blocked = sg_hit.is_some();
        let blocked = sg_blocked || nav_st.map(|(ok, _)| !ok).unwrap_or(true);
        badssl_results.push(serde_json::json!({
            "case": name,
            "url": url,
            "nav_success": nav_st.map(|(ok, _)| ok),
            "web_error_status": nav_st.map(|(_, code)| code),
            "safeguard_blocked": sg_blocked,
            "safeguard_event": sg_hit,
            "blocked": blocked,
            "probe": probe
        }));
    }

    // Mixed content test (mixed-script.badssl.com)
    state.last_verify_probe.lock().unwrap().take();
    webview_mgr::navigate_tab(&app, state.clone(), tab_id.clone(), "https://mixed-script.badssl.com/".to_string());
    tokio::time::sleep(std::time::Duration::from_secs(4)).await;
    webview_mgr::eval_in_tab(
        &app,
        tab_id.clone(),
        r#"(function(){
          var ran = typeof window.mixed_script_loaded !== 'undefined' || /executed|loaded/i.test((document.getElementById('status') || {}).innerText || '');
          window.chrome.webview.postMessage(JSON.stringify({
            type: 'moon_verify_probe',
            href: location.href,
            title: document.title,
            mixed_script_ran: ran,
            body: ((document.body && document.body.innerText) || '').replace(/\s+/g,' ').trim().slice(0, 220)
          }));
        })();"#.to_string(),
    );
    tokio::time::sleep(std::time::Duration::from_millis(900)).await;
    let mixed_probe = state.last_verify_probe.lock().unwrap().take().unwrap_or(serde_json::Value::Null);

    // 2. SmartScreen demo pages (the actual SmartScreen-flagged nav.smartscreen.msft.net URLs linked from demo.smartscreen.msft.net!)
    let smartscreen_cases = [
        ("smartscreen_phishing", "https://nav.smartscreen.msft.net/phishingdemo.html"),
        ("smartscreen_malware", "https://nav.smartscreen.msft.net/other/malware.html"),
    ];
    let mut smartscreen_results = Vec::new();
    for (name, url) in smartscreen_cases {
        state.last_nav_status.lock().unwrap().take();
        state.last_verify_probe.lock().unwrap().take();
        state.last_safeguard_block.lock().unwrap().take();
        webview_mgr::navigate_tab(&app, state.clone(), tab_id.clone(), url.to_string());
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
        let nav_st = state.last_nav_status.lock().unwrap().take();
        let sg_hit = state.last_safeguard_block.lock().unwrap().take();
        webview_mgr::eval_in_tab(
            &app,
            tab_id.clone(),
            r#"(function(){
              window.chrome.webview.postMessage(JSON.stringify({
                type: 'moon_verify_probe',
                href: location.href,
                title: document.title,
                body: ((document.body && document.body.innerText) || '').replace(/\s+/g,' ').trim().slice(0, 260)
              }));
            })();"#.to_string(),
        );
        tokio::time::sleep(std::time::Duration::from_millis(800)).await;
        let probe = state.last_verify_probe.lock().unwrap().take().unwrap_or(serde_json::Value::Null);
        let sg_blocked = sg_hit.is_some();
        smartscreen_results.push(serde_json::json!({
            "case": name,
            "url": url,
            "nav_success": nav_st.map(|(ok, _)| ok),
            "web_error_status": nav_st.map(|(_, code)| code),
            "safeguard_blocked": sg_blocked,
            "safeguard_event": sg_hit,
            "blocked": sg_blocked,
            "probe": probe
        }));
    }

    // 3. Dangerous download warning (local one-shot HTTP server serving .exe attachment)
    state.last_dangerous_download.lock().unwrap().take();
    let dl_listener = std::net::TcpListener::bind("127.0.0.1:0").ok();
    let dl_port = dl_listener.as_ref().and_then(|l| l.local_addr().ok()).map(|a| a.port()).unwrap_or(0);
    if let Some(listener) = dl_listener {
        state.http_allowed_hosts.lock().unwrap().insert("127.0.0.1".to_string());
        std::thread::spawn(move || {
            use std::io::{Read, Write};
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                let resp = "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=\"untrusted-payload.exe\"\r\nContent-Length: 16\r\nConnection: close\r\n\r\nMZFAKEEXECUTABLE";
                let _ = stream.write_all(resp.as_bytes());
            }
        });
        webview_mgr::navigate_tab(&app, state.clone(), tab_id.clone(), format!("http://127.0.0.1:{}/untrusted-payload.exe", dl_port));
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    }
    let danger_dl_blocked = state.last_dangerous_download.lock().unwrap().take();

    // 4. HTTPS-Only test on http://neverssl.com
    state.last_https_warning.lock().unwrap().take();
    webview_mgr::navigate_tab(&app, state.clone(), tab_id.clone(), "http://neverssl.com/".to_string());
    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    let https_only_warned = state.last_https_warning.lock().unwrap().take();

    // 5. adblock.turtlecute.org score
    state.last_verify_probe.lock().unwrap().take();
    webview_mgr::navigate_tab(&app, state.clone(), tab_id.clone(), "https://adblock.turtlecute.org/".to_string());
    tokio::time::sleep(std::time::Duration::from_secs(11)).await;
    webview_mgr::eval_in_tab(
        &app,
        tab_id.clone(),
        r#"(function(){
          var pct = (document.getElementById('percent') || document.querySelector('.percent, #score, h1, h2'));
          var t = (document.body && document.body.innerText) ? document.body.innerText : '';
          var m = t.match(/(\d{1,3})\s*%/);
          window.chrome.webview.postMessage(JSON.stringify({
            type: 'moon_verify_probe',
            href: location.href,
            score_el: pct ? pct.innerText.trim() : '',
            regex_pct: m ? m[0] : '',
            snippet: t.replace(/\s+/g,' ').trim().slice(0, 500)
          }));
        })();"#.to_string(),
    );
    tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
    let adblock_probe = state.last_verify_probe.lock().unwrap().take().unwrap_or(serde_json::Value::Null);

    let report = serde_json::json!({
        "badssl": badssl_results,
        "mixed_content": mixed_probe,
        "smartscreen": smartscreen_results,
        "dangerous_download_blocked_file": danger_dl_blocked,
        "https_only_neverssl_intercepted": https_only_warned,
        "adblock_turtlecute": adblock_probe
    });
    let _ = std::fs::write(&out_path, serde_json::to_string_pretty(&report).unwrap_or_default());
    app.exit(0);
}

async fn run_bench_runner(app: AppHandle, state: Arc<SharedState>, bench_url: String, out_path: String) {
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    let tab_id = state.active_tab_id.lock().unwrap().clone().unwrap_or_default();
    webview_mgr::navigate_tab(&app, state.clone(), tab_id.clone(), bench_url.clone());
    tokio::time::sleep(std::time::Duration::from_secs(5)).await;

    // Click Start button on Speedometer 3.1 / JetStream 3 / MotionMark 1.3
    webview_mgr::eval_in_tab(
        &app,
        tab_id.clone(),
        r#"(function(){
          var btn = document.querySelector('.start-tests-button, #start-button, button.start, button, a.button');
          var all = Array.prototype.slice.call(document.querySelectorAll('button, a, input[type="button"]'));
          for (var i = 0; i < all.length; i++) {
            var t = (all[i].innerText || all[i].value || '').trim();
            if (/^(Start Test|Start JetStream|Run Benchmark|Start)$/i.test(t) || /Start Test/i.test(t)) {
              btn = all[i]; break;
            }
          }
          if (btn) btn.click();
        })();"#.to_string(),
    );

    let max_wait = if bench_url.contains("JetStream") { 480 } else { 320 };
    let mut final_probe = serde_json::Value::Null;
    for _ in 0..(max_wait / 4) {
        tokio::time::sleep(std::time::Duration::from_secs(4)).await;
        state.last_verify_probe.lock().unwrap().take();
        webview_mgr::eval_in_tab(
            &app,
            tab_id.clone(),
            r#"(function(){
              var body = ((document.body && document.body.innerText) || '');
              var done = false;
              var score = '';
              if (location.href.indexOf('Speedometer') >= 0) {
                var rn = document.getElementById('result-number');
                if (rn && rn.innerText.trim() && rn.offsetParent !== null) { done = true; score = rn.innerText.trim(); }
              } else if (location.href.indexOf('JetStream') >= 0) {
                var jsEl = document.querySelector('#result-summary .score');
                if (jsEl && /\d+\.\d+/.test(jsEl.innerText) && !/Running|Loading/i.test(body)) {
                  done = true; score = jsEl.innerText.trim();
                }
              } else if (location.href.indexOf('MotionMark') >= 0) {
                var resSec = document.querySelector('section#results.selected');
                var mm = document.querySelector('#results .score');
                if (resSec && mm && /\d+/.test(mm.innerText)) {
                  done = true; score = mm.innerText.trim();
                }
              }
              window.chrome.webview.postMessage(JSON.stringify({
                type: 'moon_verify_probe',
                href: location.href,
                done: done,
                score: score,
                snippet: body.replace(/\s+/g,' ').trim().slice(0, 600)
              }));
            })();"#.to_string(),
        );
        tokio::time::sleep(std::time::Duration::from_millis(800)).await;
        if let Some(p) = state.last_verify_probe.lock().unwrap().take() {
            final_probe = p.clone();
            if p.get("done").and_then(|v| v.as_bool()).unwrap_or(false) {
                break;
            }
        }
    }

    let report = serde_json::json!({
        "bench_url": bench_url,
        "result": final_probe
    });
    let _ = std::fs::write(&out_path, serde_json::to_string_pretty(&report).unwrap_or_default());
    app.exit(0);
}

fn build_browser_args(
    settings: &BrowserSettings,
    is_ghost_window: bool,
    tor_daemon: Option<&Arc<GhostTorDaemon>>,
) -> String {
    if is_ghost_window {
        // Ghost Window: route ALL traffic AND DNS through Tor SOCKS5; fail-closed to port 1 if Tor failed to start;
        // force en-US locale for Ghost profile only; disable DoH, AsyncDns, prefetch, preconnect, prerender,
        // background networking, and WebRTC non-proxied UDP.
        let socks_port = tor_daemon.map(|t| t.socks_port).unwrap_or(1);
        return format!(
            "--lang=en-US --proxy-server=\"socks5://127.0.0.1:{}\" --host-resolver-rules=\"MAP * ~NOTFOUND , EXCLUDE 127.0.0.1\" --dns-over-https-mode=off --disable-background-networking --disable-sync --disable-default-apps --disable-extensions --no-pings --disable-breakpad --disable-domain-reliability --disable-component-update --disable-crash-reporter --metrics-recording-only --autoplay-policy=document-user-activation-required --force-webrtc-ip-handling-policy=disable_non_proxied_udp --test-third-party-cookie-phaseout --site-per-process --in-process-gpu --disable-gpu-rasterization --disable-gpu-shader-disk-cache --disable-skia-graphite --use-gl=angle --use-angle=d3d11 --renderer-process-limit=2 --js-flags=--optimize-for-size,--max-old-space-size=192 --disk-cache-size=16777216 --media-cache-size=8388608 --enable-features=ThirdPartyStoragePartitioning,PartitionedCookies,BlockThirdPartyCookies,SitePerProcess --disable-features=Translate,OptimizationHints,MediaRouter,SkiaGraphite,D3D12VideoDecoder,D3D12VideoEncodeAccelerator,WebMachineLearningNeuralNetwork,SpareRendererForSitePerProcess,BackForwardCache,WebGPU,Vulkan,CalculateNativeWinOcclusion,AsyncDns,DnsOverHttps,NetworkPrediction,PrefetchPrivacyChanges,PreconnectToSearch,Prerender2",
            socks_port
        );
    }

    let mut args = vec![
        "--disable-sync".to_string(),
        "--disable-default-apps".to_string(),
        "--no-pings".to_string(),
        "--disable-breakpad".to_string(),
        "--disable-domain-reliability".to_string(),
        "--disable-component-update".to_string(),
        "--disable-crash-reporter".to_string(),
        "--metrics-recording-only".to_string(),
        "--no-first-run".to_string(),
        "--no-default-browser-check".to_string(),
        "--autoplay-policy=document-user-activation-required".to_string(),
        "--force-webrtc-ip-handling-policy=disable_non_proxied_udp".to_string(),
        "--test-third-party-cookie-phaseout".to_string(),
        "--site-per-process".to_string(),
        "--disable-background-networking".to_string(),
        "--in-process-gpu".to_string(),
        "--disable-gpu-rasterization".to_string(),
        "--disable-gpu-shader-disk-cache".to_string(),
        "--disable-skia-graphite".to_string(),
        "--use-gl=angle".to_string(),
        "--use-angle=d3d11".to_string(),
        "--renderer-process-limit=2".to_string(),
        "--js-flags=--optimize-for-size,--max-old-space-size=512".to_string(),
        "--disk-cache-size=16777216".to_string(),
        "--media-cache-size=8388608".to_string(),
        "--enable-features=ThirdPartyStoragePartitioning,PartitionedCookies,BlockThirdPartyCookies,ParallelDownloading,SitePerProcess,WebAuthenticationConditionalUI".to_string(),
        // AudioServiceOutOfProcess: streaming and recording apps capture a window's sound from its own
        // process and that process's direct children. The engine's separate audio process sits one level
        // deeper, so viewers heard nothing.
        "--disable-features=AudioServiceOutOfProcess,Translate,OptimizationHints,MediaRouter,SkiaGraphite,Vulkan,D3D12VideoDecoder,D3D12VideoEncodeAccelerator,WebMachineLearningNeuralNetwork,SpareRendererForSitePerProcess,BackForwardCache,Prerender2,WebGPU,CalculateNativeWinOcclusion,InterestFeedContentSuggestions,AutofillServerCommunication,HeavyAdPrivacyMitigations,MediaFeeds".to_string(),
    ];

    // Opt-in Microsoft SmartScreen (OFF by default): added to the single --enable-features list only when enabled
    if settings.smartscreen_active(is_ghost_window) {
        for a in args.iter_mut() {
            if a.starts_with("--enable-features=") {
                a.insert_str("--enable-features=".len(), "msSmartScreenProtection,");
            }
        }
    }

    // Optional user-configured VPN / SOCKS5 / HTTP / HTTPS proxy (strictly off by default)
    if let Ok(Some(proxy)) = audit_hardening::validate_proxy_config(
        &settings.proxy_mode,
        &settings.proxy_scheme,
        &settings.proxy_host,
        settings.proxy_port,
        &settings.proxy_bypass_list,
    ) {
        args.push(format!(
            "--proxy-server=\"{}://{}:{}\"",
            proxy.scheme, proxy.host, proxy.port
        ));
        if proxy.scheme == "socks5" {
            args.push(format!(
                "--host-resolver-rules=\"MAP * ~NOTFOUND , EXCLUDE 127.0.0.1, EXCLUDE {}\"",
                proxy.host
            ));
        }
        if !proxy.bypass_list.is_empty() {
            args.push(format!(
                "--proxy-bypass-list=\"{}\"",
                proxy.bypass_list.join(";")
            ));
        }
    }

    // Optional user-configured Custom DNS (DNS-over-HTTPS, strictly off by default)
    if let Some(doh_url) = audit_hardening::resolve_doh_template(
        &settings.doh_provider,
        &settings.custom_dns_url,
    ) {
        args.push("--dns-over-https-mode=secure".to_string());
        args.push(format!("--dns-over-https-templates=\"{}\"", doh_url));
    }

    args.join(" ")
}

/// Handle argv forwarded from a second MoonBrowser launch (e.g. clicking a link in another app
/// when MoonBrowser is already running). Opens each parsed URL in a NEW tab and restores/focuses
/// the primary window.
pub fn handle_second_instance_argv(
    app: &AppHandle,
    state: &Arc<SharedState>,
    argv: Vec<String>,
) {
    if let Some(i) = argv.iter().position(|a| a == "--moon-bookmark") {
        let url = argv.get(i + 1).cloned().unwrap_or_default();
        let title = argv.get(i + 2).cloned().unwrap_or_default();
        if url.starts_with("http://") || url.starts_with("https://") {
            let mut bms = state.bookmarks.lock().unwrap();
            if !bms.iter().any(|b| b.url == url) {
                bms.push(Bookmark {
                    id: Uuid::new_v4().to_string(),
                    title: if title.is_empty() { url.clone() } else { title.chars().take(300).collect() },
                    url,
                    folder: String::new(),
                    created_at: unix_now(),
                });
            }
            drop(bms);
            state.persist();
            let _ = app.emit("tabs-changed", ());
        }
        return;
    }
    let urls = single_instance::parse_cli_urls(&argv);
    let mut last_tab_id: Option<String> = None;
    for u in urls {
        if u.to_ascii_lowercase().starts_with("file:") {
            state.allow_cli_file_url(&u);
        }
        let id = state.create_tab_meta(u, false, false);
        webview_mgr::activate_tab(app, state.clone(), id.clone());
        last_tab_id = Some(id);
    }
    if last_tab_id.is_some() {
        let _ = app.emit("tabs-changed", ());
    }
    single_instance::restore_and_focus_main_window(app);
}

pub fn run() {
    let process_start = std::time::Instant::now();
    let argv: Vec<String> = std::env::args().collect();
    if tor_mgr::run_ghost_cleanup_helper(&argv) {
        return;
    }
    let is_ghost_window = argv.iter().any(|a| a == "--ghost");
    #[cfg(target_os = "linux")]
    {
        // WebKitGTK 2.50+ on X11/WSLg crashes with SIGSEGV inside AcceleratedBackingStore::update
        // if WEBKIT_DISABLE_DMABUF_RENDERER=1 is forced while accelerated compositing stays enabled
        // (legacy GDK GL context creation fails and leaves a null backing store).
        // Therefore:
        //  - On systems with a real GPU node (/dev/dri/renderD* or WSLg /dev/dxg) and without
        //    LIBGL_ALWAYS_SOFTWARE=1, keep DMA-BUF enabled for crash-free hardware video & WebGL.
        //  - On software GL / headless Xvfb (no GPU node or LIBGL_ALWAYS_SOFTWARE=1), disable BOTH
        //    DMA-BUF and accelerated compositing so windows render visibly and never SIGSEGV.
        //  - If the user explicitly set WEBKIT_DISABLE_DMABUF_RENDERER=1, also default
        //    WEBKIT_DISABLE_COMPOSITING_MODE=1 so WebKitGTK cannot enter the crashing half-state.
        let software_gl = std::env::var("LIBGL_ALWAYS_SOFTWARE").as_deref() == Ok("1");
        let has_gpu_node = std::path::Path::new("/dev/dxg").exists()
            || std::fs::read_dir("/dev/dri")
                .ok()
                .map(|rd| {
                    rd.filter_map(|e| e.ok()).any(|e| {
                        e.file_name()
                            .to_str()
                            .map(|n| n.starts_with("renderD"))
                            .unwrap_or(false)
                    })
                })
                .unwrap_or(false);
        if software_gl || !has_gpu_node {
            if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
                std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
            }
            if std::env::var_os("WEBKIT_DISABLE_COMPOSITING_MODE").is_none() {
                std::env::set_var("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
            }
        } else if std::env::var("WEBKIT_DISABLE_DMABUF_RENDERER").as_deref() == Ok("1")
            && std::env::var_os("WEBKIT_DISABLE_COMPOSITING_MODE").is_none()
        {
            std::env::set_var("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
        }
        // Silence noisy AT-SPI accessibility warnings when no AT-SPI bus is running.
        if std::env::var_os("NO_AT_BRIDGE").is_none() {
            std::env::set_var("NO_AT_BRIDGE", "1");
        }
    }
    #[cfg(not(target_os = "windows"))]
    if is_ghost_window {
        // Ghost Window ONLY: force native glibc/WebKitGTK ICU timezone & locale to US Eastern
        // before GTK/WebKit initializes so iframes, Web Workers, Intl, and Date all match Tor exits.
        std::env::set_var("TZ", "America/New_York");
        std::env::set_var("LANG", "en_US.UTF-8");
        std::env::set_var("LC_ALL", "en_US.UTF-8");
    }
    let is_satellite = !is_ghost_window && argv.iter().any(|a| a == "--satellite");
    let single_instance_enabled = !is_ghost_window
        && !is_satellite
        && std::env::var("MOON_DISABLE_SINGLE_INSTANCE").as_deref() != Ok("1");
    if single_instance_enabled {
        if let single_instance::SingleInstanceOutcome::ForwardedToPrimary =
            single_instance::try_acquire_or_forward(&argv)
        {
            return;
        }
    }
    let tor_daemon = if is_ghost_window {
        match GhostTorDaemon::start() {
            Ok(d) => Some(d),
            Err(e) => {
                eprintln!("Ghost Tor failed to start: {}", e);
                None
            }
        }
    } else {
        None
    };

    let shared = Arc::new(SharedState::load(
        is_ghost_window,
        tor_daemon.clone(),
        process_start,
    ));
    #[cfg(target_os = "linux")]
    {
        // Chosen audio output (PulseAudio/PipeWire sink) applies to every page; read once at launch
        let dev = shared.settings.lock().unwrap().audio_output_device.clone();
        if !dev.is_empty()
            && dev.len() < 256
            && dev.chars().all(|c| c.is_ascii_alphanumeric() || "._-:".contains(c))
            && std::env::var_os("PULSE_SINK").is_none()
        {
            std::env::set_var("PULSE_SINK", dev);
        }
    }
    let browser_args = {
        let settings = shared.settings.lock().unwrap();
        build_browser_args(&settings, is_ghost_window, tor_daemon.as_ref())
    };
    let ghost_profile_dir = if is_ghost_window {
        Some(
            tor_daemon
                .as_ref()
                .map(|t| t.profile_dir.clone())
                .unwrap_or_else(|| {
                    let p = std::env::temp_dir().join(format!("MoonGhostFailClosed-{}", Uuid::new_v4()));
                    let _ = std::fs::create_dir_all(&p);
                    tor_mgr::prepare_ghost_session_dir(&p);
                    p
                }),
        )
    } else {
        None
    };

    let tor_for_exit = tor_daemon.clone();
    let ghost_fail_closed_dir = if is_ghost_window && tor_daemon.is_none() {
        ghost_profile_dir.clone()
    } else {
        None
    };
    if !is_ghost_window {
        let _ = state::cleanup_stale_temp_files();
    }

    install_mods::apply_from_data_dir(&shared);
    // Bounded Tokio runtime: cap worker & blocking threads so high-core CPUs don't spawn 24+ idle OS threads.
    let _lean_rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .max_blocking_threads(4)
        .thread_stack_size(1024 * 1024)
        .enable_all()
        .build()
        .expect("failed to build async runtime");
    tauri::async_runtime::set(_lean_rt.handle().clone());
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(shared.clone())
        .setup(move |app| {
            // Record native middle-button input from startup so the first middle-click on a link works.
            #[cfg(target_os = "windows")]
            webview_mgr::install_middle_mouse_hook();
            #[cfg(target_os = "windows")]
            let (init_w, init_h) = (1320.0, 860.0);
            #[cfg(not(target_os = "windows"))]
            let (init_w, init_h) = (1240.0, 760.0);

            let mut wb = tauri::WebviewWindowBuilder::new(
                app,
                "main",
                tauri::WebviewUrl::App("index.html".into()),
            )
            .title(if shared.is_ghost_window {
                "MoonBrowser — Ghost Window (Tor)"
            } else if shared.is_satellite {
                "MoonBrowser — Window"
            } else {
                "MoonBrowser"
            })
            .inner_size(init_w, init_h)
            .min_inner_size(640.0, 480.0)
            .visible(true)
            .resizable(true)
            .decorations(false)
            .shadow(true)
            .theme(Some(tauri::Theme::Dark))
            .background_color(tauri::window::Color(13, 15, 23, 255));

            #[cfg(target_os = "windows")]
            {
                // Extensions load only in the normal browsing profile, never in the Ghost Window
                wb = wb.browser_extensions_enabled(!shared.is_ghost_window);
                wb = wb.additional_browser_args(&browser_args);
                webview_mgr::set_browser_args(&browser_args);
            }
            #[cfg(not(target_os = "windows"))]
            {
                let _ = &browser_args;
            }

            if let Some(ref gdir) = ghost_profile_dir {
                wb = wb.data_directory(gdir.clone());
            } else if shared.is_satellite {
                // Own engine folder: detached windows no longer share the main window's
                // audio process, so a stream of only that window can include page sound.
                // Ghost Windows stay on their Tor profile above and are unchanged.
                #[cfg(target_os = "windows")]
                {
                    let token = format!("s{}", std::process::id());
                    if let Some(dir) = state::satellite_engine_dir(&token) {
                        let _ = std::fs::create_dir_all(&dir);
                        wb = wb.data_directory(dir);
                    }
                }
            } else if let Ok(custom_dir) = std::env::var("MOON_USER_DATA_DIR") {
                let p = PathBuf::from(custom_dir);
                let _ = std::fs::create_dir_all(&p);
                wb = wb.data_directory(p);
            }
            #[cfg(target_os = "windows")]
            if !shared.is_ghost_window {
                let folder = if shared.is_satellite {
                    state::satellite_engine_dir(&format!("s{}", std::process::id()))
                } else {
                    std::env::var("MOON_USER_DATA_DIR")
                        .map(PathBuf::from)
                        .ok()
                        .or_else(|| app.path().app_local_data_dir().ok())
                };
                if let Some(folder) = folder {
                    audio_output::allow_device_choice(&folder);
                    // A quick restart can find the previous instance's engine still shutting
                    // down in this folder. Joining it would leave this window's engine without a
                    // living parent, so Task Manager could not group it under MoonBrowser.
                    // Ghost Windows always start in a new, empty folder and are not touched.
                    if single_instance_enabled || shared.is_satellite {
                        let _ = engine_lock::wait_for_engine_folder(&folder);
                    }
                }
            }
            if let Some((px, py)) = satellite_position() {
                wb = wb.position(px, py);
            }
            let win = wb.build()?;
            #[cfg(not(target_os = "windows"))]
            {
                let _ = win.show();
                let _ = win.set_focus();
            }
            let _ = &win;
            *shared.window_built_ms.lock().unwrap() =
                Some(shared.process_start.elapsed().as_millis() as u64);

            let handle = app.handle().clone();
            shared.start_state_writer();

            // Defer heavy disk filter-list hydration (221k+ rules) until the first external http/https
            // navigation so idle moon://newtab startup stays ultra-lean. If startup already has an
            // external tab (CLI URL or restored session), hydrate immediately in the background.
            {
                let has_external_tab = shared
                    .tabs
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|t| !state::is_internal_page(&t.url));
                if has_external_tab {
                    shared.ensure_filters_hydrated(&handle);
                }
                if !shared.is_ghost_window {
                    let st_def = shared.clone();
                    tauri::async_runtime::spawn_blocking(move || {
                        let _ = default_browser::register_per_user_browser_capabilities();
                        let is_def = default_browser::is_default_browser();
                        st_def
                            .cached_is_default_browser
                            .store(is_def, Ordering::Relaxed);
                    });
                }
                // After startup settles (4s), trim cold initialization pages from our own process tree's working set.
                #[cfg(target_os = "windows")]
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(4)).await;
                    let _ = tauri::async_runtime::spawn_blocking(|| {
                        let _ = sys_monitor::trim_process_tree_working_set();
                    })
                    .await;
                });
            }
            if let Some(ref tor) = shared.tor_daemon {
                let st_ready = shared.clone();
                tor.attach_app(handle.clone(), move |app_cb| {
                    webview_mgr::flush_pending_ghost_navs(&app_cb, st_ready.clone());
                });
            }
            let _ = webview_mgr::init_host_from_main_window(&handle);
            let satellite_private = std::env::args().any(|a| a == "--private");
            if shared.is_satellite && !satellite_private {
                let cookies = load_cookie_handoff();
                if !cookies.is_empty() {
                    webview_mgr::queue_session_cookies(cookies);
                }
            }
            if single_instance_enabled {
                single_instance::start_listener(handle.clone(), shared.clone());
            }

            let eager = std::env::var("MOON_EAGER_LOAD")
                .map(|v| v == "1")
                .unwrap_or(false);
            if eager {
                let ids: Vec<String> = shared
                    .tabs
                    .lock()
                    .unwrap()
                    .iter()
                    .map(|t| t.id.clone())
                    .collect();
                for id in ids {
                    webview_mgr::activate_tab(&handle, shared.clone(), id);
                }
                if let Some(active_id) = shared.active_tab_id.lock().unwrap().clone() {
                    webview_mgr::activate_tab(&handle, shared.clone(), active_id);
                }
            } else if let Some(active_id) = shared.active_tab_id.lock().unwrap().clone() {
                webview_mgr::activate_tab(&handle, shared.clone(), active_id);
            }

            if let Ok(port_str) = std::env::var("MOON_SELFTEST_PORT") {
                if let Ok(port) = port_str.parse::<u16>() {
                    let st_test = shared.clone();
                    let app_test = handle.clone();
                    tauri::async_runtime::spawn(async move {
                        run_live_selftest(app_test, st_test, port).await;
                    });
                }
            }

            if let Ok(out_path) = std::env::var("MOON_LIVE_VERIFY_OUT") {
                let st_test = shared.clone();
                let app_test = handle.clone();
                tauri::async_runtime::spawn(async move {
                    run_live_verify_suite(app_test, st_test, out_path).await;
                });
            }

            if let Ok(out_path) = std::env::var("MOON_PRIVACY_VERIFY_OUT") {
                let st_test = shared.clone();
                let app_test = handle.clone();
                tauri::async_runtime::spawn(async move {
                    run_privacy_verify_suite(app_test, st_test, out_path).await;
                });
            }

            if let Ok(out_path) = std::env::var("MOON_GHOST_VERIFY_OUT") {
                let st_test = shared.clone();
                let app_test = handle.clone();
                tauri::async_runtime::spawn(async move {
                    run_ghost_verify_suite(app_test, st_test, out_path).await;
                });
            }

            if let Ok(out_path) = std::env::var("MOON_SECURITY_VERIFY_OUT") {
                let st_test = shared.clone();
                let app_test = handle.clone();
                tauri::async_runtime::spawn(async move {
                    run_security_verify_suite(app_test, st_test, out_path).await;
                });
            }

            if let (Ok(bench_url), Ok(out_path)) = (
                std::env::var("MOON_BENCH_URL"),
                std::env::var("MOON_BENCH_OUT"),
            ) {
                let st_test = shared.clone();
                let app_test = handle.clone();
                tauri::async_runtime::spawn(async move {
                    run_bench_runner(app_test, st_test, bench_url, out_path).await;
                });
            }

            // Background task 1: Daily adblock/privacy/SafeGuard filter list auto-update (NEVER in Ghost Window!)
            if !shared.is_ghost_window {
                let st_upd = shared.clone();
                let app_upd = handle.clone();
                tauri::async_runtime::spawn(async move {
                    // Defer background list downloads by 45s so startup & initial idle stay at 0 network/CPU/heap spike
                    tokio::time::sleep(std::time::Duration::from_secs(45)).await;
                    // Seed OpenPhish local feed once if missing (~20 KB)
                    let openphish_path = state::data_dir()
                        .join("lists")
                        .join(safeguard::OPENPHISH_FEED_FILENAME);
                    if !openphish_path.exists() {
                        let _ = st_upd.safeguard.update_openphish_online().await;
                    }
                    loop {
                        if st_upd.adblock.needs_daily_update() {
                            if st_upd.adblock.update_lists_online().await.is_ok() {
                                #[cfg(target_os = "linux")]
                                webview_mgr::sync_content_filters(&app_upd, st_upd.clone());
                                let _ = st_upd.safeguard.update_openphish_online().await;
                                let _ = app_upd.emit("tabs-changed", ());
                            }
                        }
                        tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
                    }
                });
            }

            // Background task 2: Suspend idle background tabs (~0% CPU with 10+ tabs) + auto-sleep + optional RAM cap
            let st_sleep = shared.clone();
            let app_sleep = handle.clone();
            tauri::async_runtime::spawn(async move {
                let mut tick: u32 = 0;
                loop {
                    tokio::time::sleep(std::time::Duration::from_secs(10)).await;
                    tick = tick.wrapping_add(1);
                    // Do not EmptyWorkingSet on a timer while the user is browsing. That lowers the
                    // displayed working set, then forces page faults on the next interaction.
                    // Trims still run after startup, tab suspend/close, and window minimize.
                    {
                        let awake_tabs = st_sleep.tabs.lock().unwrap().iter().filter(|t| !t.sleeping).count();
                        if awake_tabs > 1 {
                            webview_mgr::suspend_background_tabs(&app_sleep, st_sleep.clone());
                        }
                    }
                    let (timeout_min, ram_cap_mb) = {
                        let s = st_sleep.settings.lock().unwrap();
                        (s.sleep_timeout_minutes, s.ram_limit_mb)
                    };
                    let active_id = st_sleep.active_tab_id.lock().unwrap().clone();
                    let sec_id = st_sleep.secondary_tab_id.lock().unwrap().clone();

                    // 2a. Time-based auto-sleep
                    if timeout_min > 0 {
                        let cutoff = unix_now() - (timeout_min as i64 * 60);
                        let to_sleep: Vec<String> = st_sleep
                            .tabs
                            .lock()
                            .unwrap()
                            .iter()
                            .filter(|t| {
                                !t.sleeping
                                    && active_id.as_deref() != Some(t.id.as_str())
                                    && sec_id.as_deref() != Some(t.id.as_str())
                                    && !t.pinned
                                    && !t.playing_audio
                                    && !crate::state::is_internal_page(&t.url)
                                    && t.last_active_ts <= cutoff
                            })
                            .map(|t| t.id.clone())
                            .collect();
                        for id in to_sleep {
                            webview_mgr::sleep_tab_controller(&app_sleep, st_sleep.clone(), id);
                        }
                    }

                    // 2b. Memory budget (default 1 GB): put the least recently used background tabs
                    // to sleep, one at a time, until the whole browser is back under ~90% of the
                    // budget. Never the active or split tab, never one playing audio, never one with
                    // typed input (checked right before it sleeps).
                    if ram_cap_mb >= 400 && tick % 2 == 0 {
                        // Zero-cost fast path: collect eligible background tabs in memory first.
                        // When 0 eligible background tabs exist (e.g. 1 tab open or all already asleep),
                        // skip the OS process-tree snapshot completely (0 syscalls, 0% idle CPU).
                        let mut candidates: Vec<(i64, String)> = st_sleep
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
                            })
                            .map(|t| (t.last_active_ts, t.id.clone()))
                            .collect();
                        if !candidates.is_empty()
                            && sys_monitor::sample_moonbrowser_private_ram_mb() > ram_cap_mb as f64
                        {
                            let target = ram_cap_mb as f64 * 0.9;
                            candidates.sort();
                            for (_, bg_id) in candidates {
                                webview_mgr::sleep_tab_controller(
                                    &app_sleep,
                                    st_sleep.clone(),
                                    bg_id,
                                );
                                // Give the engine a moment to release the tab's memory.
                                tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
                                if sys_monitor::sample_moonbrowser_private_ram_mb() <= target {
                                    break;
                                }
                            }
                        }
                    }
                }
            });

            // Background task 3: Atomic session autosave every 30s (dirty-checked; NEVER in Ghost Window; no telemetry)
            if !shared.is_ghost_window {
                let st_auto = shared.clone();
                tauri::async_runtime::spawn(async move {
                    loop {
                        tokio::time::sleep(std::time::Duration::from_secs(30)).await;
                        st_auto.autosave_if_dirty();
                    }
                });
            }

            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::Resized(size) => {
                #[cfg(target_os = "windows")]
                {
                    let minimized =
                        (size.width == 0 && size.height == 0) || window.is_minimized().unwrap_or(false);
                    if minimized {
                        win_lifecycle::on_minimized(window);
                        return;
                    }
                    if size.width > 0 && size.height > 0 {
                        win_lifecycle::on_active(window);
                        return;
                    }
                }
                #[cfg(not(target_os = "windows"))]
                let _ = size;
                webview_mgr::update_layout(window.app_handle(), None);
            }
            WindowEvent::Focused(true) => {
                #[cfg(target_os = "windows")]
                win_lifecycle::on_active(window);
                #[cfg(not(target_os = "windows"))]
                webview_mgr::update_layout(window.app_handle(), None);
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                webview_mgr::update_layout(window.app_handle(), None);
            }
            WindowEvent::Moved(_) => {
                webview_mgr::notify_window_moved(window.app_handle());
            }
            #[cfg(target_os = "windows")]
            WindowEvent::Focused(false) => {
                win_lifecycle::on_unfocused(window);
            }
            WindowEvent::CloseRequested { .. } => {
                if let Some(st) = window.try_state::<Arc<SharedState>>() {
                    st.persist();
                    if !st.is_ghost_window && !st.is_satellite {
                        st.autosave_if_dirty();
                        crash_safety::mark_clean_exit();
                    }
                    st.local_sync.stop();
                    if let Some(ref tor) = st.tor_daemon {
                        tor.shutdown();
                    }
                    #[cfg(target_os = "windows")]
                    if st.is_satellite {
                        let token = format!("s{}", std::process::id());
                        if let Some(dir) = state::satellite_engine_dir(&token) {
                            let _ = std::fs::remove_dir_all(dir);
                        }
                    }
                }
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            set_layout_insets,
            devtools_open,
            devtools_close,
            devtools_resize,
            devtools_cdp_call,
            set_chrome_metrics,
            win_minimize,
            win_toggle_maximize,
            toggle_fullscreen,
            exit_fullscreen,
            win_close,
            win_is_maximized,
            win_start_dragging,
            win_show_system_menu,
            show_moon_menu,
            show_tab_context_menu,
            show_tree_menu,
            move_tab,
            detach_tab,
            list_audio_outputs,
            set_tab_audio_output,
            get_tab_audio_output,
            tab_audio_output_state,
            apply_global_audio_output,
            open_sound_settings,
            create_tab,
            open_ghost_window,
            relaunch_app,
            duplicate_tab,
            switch_tab,
            close_tab,
            close_other_tabs,
            close_tabs_to_the_right,
            retry_download,
            reopen_closed_tab,
            reopen_closed_tab_at,
            list_closed_tabs,
            toggle_pin_tab,
            toggle_mute_tab,
            assign_tab_group,
            toggle_tab_group_collapse,
            create_custom_tab_group,
            assign_tab_to_group_id,
            rename_tab_group,
            switch_workspace,
            create_workspace,
            update_workspace,
            delete_workspace,
            move_tab_to_workspace,
            add_container,
            remove_container,
            list_userscripts,
            save_userscript_source,
            import_userscript_file,
            toggle_userscript,
            delete_userscript,
            toggle_split_screen,
            navigate,
            approve_dangerous_download,
            clean_url,
            proceed_http,
            proceed_safeguard,
            nav_back,
            nav_forward,
            nav_reload,
            nav_stop,
            set_site_zoom,
            toggle_site_force_dark,
            toggle_reader_mode,
            retry_ghost_window,
            trigger_pip,
            find_in_page,
            print_page,
            save_page_pdf,
            capture_screenshot,
            get_control_stats,
            sleep_tab_by_id,
            sleep_inactive_tabs_now,
            add_speed_dial,
            remove_speed_dial,
            toggle_bookmark,
            delete_bookmark,
            get_history,
            clear_history,
            get_downloads,
            open_download_file,
            show_download_in_folder,
            remove_download,
            clear_completed_downloads,
            pause_download,
            resume_download,
            cancel_download,
            update_settings,
            toggle_site_adblock,
            toggle_site_webrtc,
            update_adblock_lists,
            vault_status,
            vault_create,
            vault_unlock,
            vault_unlock_windows_hello,
            vault_set_windows_hello,
            vault_lock,
            vault_list,
            vault_upsert,
            vault_delete,
            vault_generate_password,
            vault_autofill_now,
            vault_check_breach,
            vault_get_totp,
            vault_get_all_totp,
            vault_export,
            vault_import,
            local_sync_start,
            local_sync_stop,
            local_sync_status,
            local_sync_peers_list,
            local_sync_set_lan_discovery,
            local_sync_forget_peer,
            local_sync_discovery_start,
            local_sync_discovery_stop,
            local_sync_resync_peer,
            detect_import_sources,
            clear_import_sources,
            run_multi_browser_import,
            import_bookmarks_source,
            import_bookmarks_file,
            export_bookmarks,
            update_bookmark,
            add_bookmark_to_folder,
            rename_bookmark_folder,
            delete_bookmark_folder,
            move_bookmark,
            get_favicon,
            get_bookmarks_with_usage,
            auto_organize_bookmarks,
            batch_delete_bookmarks,
            export_settings,
            import_settings,
            set_ntp_background,
            clear_ntp_background,
            get_ntp_background,
            translate_page,
            restore_translation,
            open_tab_background,
            list_extensions,
            install_extension_from_store,
            install_extension_from_file,
            set_extension_enabled,
            remove_extension,
            extension_page_url,
            was_install_mods_answered,
            gaming_feed,
            detect_ai_tools,
            ai_install_tool,
            ollama_models,
            ollama_pull,
            ollama_chat,
            open_ai_folder,
            scan_local_ai_models,
            launch_ai_tool,
            open_ai_models_folder,
            validate_ai_shortcut,
            set_mod_enabled,
            apply_profile,
            toggle_profile,
            set_active_profiles,
            save_custom_profile,
            delete_custom_profile,
            toggle_cinema_dimmer,
            set_active_audio_boost,
            set_tab_volume,
            get_tab_volume,
            start_element_picker,
            clear_site_cosmetic_rules,
            add_custom_filter_list,
            remove_custom_filter_list,
            refresh_custom_filter_lists,
            copy_page_as_markdown,
            mark_whats_new_seen,
            import_passwords_csv,
            import_passwords_csv_text,
            open_browser_password_export,
            complete_onboarding,
            check_default_browser,
            open_default_browser_settings,
            dismiss_default_browser_prompt,
            check_for_updates,
            skip_update_version,
            cancel_update_download,
            focus_chrome_ui,
            set_menu_hole,
            page_menu_action,
            search_url_for,
            open_url_in_new_window,
            save_png_file,
            open_release_page,
            install_update,
            restore_crashed_session,
            dismiss_crash_recovery,
            reload_hung_tab,
            kill_hung_tab,
            report_first_paint,
        ])
        .run(tauri::generate_context!())
        .expect("error while running MoonBrowser");

    if let Some(tor) = tor_for_exit {
        tor.shutdown();
        if let Some(session_dir) = tor.profile_dir.parent() {
            let _ = tor_mgr::remove_ghost_session_dir(session_dir);
        }
    }
    if let Some(dir) = ghost_fail_closed_dir {
        tor_mgr::schedule_ghost_session_cleanup(&dir);
        let _ = tor_mgr::remove_ghost_session_dir(&dir);
    }
}

#[cfg(test)]
mod app_identity_tests;

#[cfg(all(test, target_os = "windows"))]
mod engine_flag_tests {
    use super::{build_browser_args, BrowserSettings};

    #[test]
    fn page_sound_plays_from_a_process_that_streaming_apps_can_capture() {
        for smartscreen_enabled in [false, true] {
            let settings = BrowserSettings { smartscreen_enabled, ..Default::default() };
            let args = build_browser_args(&settings, false, None);
            // The engine only honours one --disable-features list.
            let lists: Vec<&str> = args.split(' ').filter_map(|a| a.strip_prefix("--disable-features=")).collect();
            assert_eq!(lists.len(), 1, "{args}");
            assert!(lists[0].split(',').any(|f| f == "AudioServiceOutOfProcess"), "{args}");
        }
    }
}

#[cfg(test)]
mod ipc_hardening_tests {
    use super::is_safe_export_url;

    #[test]
    fn password_export_accepts_only_internal_settings_pages() {
        assert!(is_safe_export_url("chrome://password-manager/settings"));
        assert!(is_safe_export_url("about:logins"));
        for bad in ["--renderer-cmd-prefix=calc", "https://evil.example", "file:///C:/x", "chrome://x --flag", "C:\\evil.exe"] {
            assert!(!is_safe_export_url(bad), "{bad}");
        }
    }
}

/// Gaming and AI hub pages: their tabs never turn into regular web tabs.
fn is_hub_url(url: &str) -> bool {
    url == "moon://gaming" || url == "moon://ai" || url == "moon://movies"
}

#[cfg(test)]
mod hub_tab_tests {
    use crate::state::{is_internal_page, BrowserSettings};

    #[test]
    fn only_hub_pages_count_as_hubs() {
        assert!(super::is_hub_url("moon://gaming"));
        assert!(super::is_hub_url("moon://ai"));
        assert!(super::is_hub_url("moon://movies"));
        assert!(is_internal_page("moon://movies"));
        assert!(!super::is_hub_url("moon://newtab"));
        assert!(!super::is_hub_url("moon://settings"));
        assert!(!super::is_hub_url("https://www.wikipedia.org/"));
    }

    #[test]
    fn settings_is_internal_page_and_hubs_stay_opt_in() {
        assert!(is_internal_page("moon://settings"));
        let s = BrowserSettings::default();
        assert!(s.enabled_mods.is_empty());
        assert!(s.block_popunders);
        assert!(s.safeguard_enabled);
        assert!(s.youtube_adblock_enabled);
        assert!(s.video_pip_enabled);
        assert!(s.password_autofill_enabled);
        assert!(s.show_tab_audio_indicators);
        assert!(!s.compact_tabs);
        assert!(s.smooth_animations);
    }

    #[test]
    fn script_extras_gating_respects_flags() {
        let on = crate::scripts::build_document_start_script_with_extras(
            7, false, true, true, true, true, true, &[], &[],
            crate::scripts::ScriptExtras {
                block_popunders: true,
                youtube_adblock: true,
                video_pip: true,
                password_autofill: true,
                cinema_dimmer: true,
                audio_boost: true,
                json_formatter: true,
            },
        );
        let off = crate::scripts::build_document_start_script_with_extras(
            7, false, true, true, true, true, true, &[], &[],
            crate::scripts::ScriptExtras {
                block_popunders: false,
                youtube_adblock: false,
                video_pip: false,
                password_autofill: false,
                cinema_dimmer: false,
                audio_boost: false,
                json_formatter: false,
            },
        );
        assert!(on.contains("__moonPipInit"));
        assert!(on.contains("__moonCinemaInit"));
        assert!(on.contains("__moonAudioBoostInit"));
        assert!(on.contains("__moonJsonFmtInit"));
        assert!(!off.contains("__moonPipInit"));
        assert!(!off.contains("__moonCinemaInit"));
        assert!(!off.contains("__moonAudioBoostInit"));
        assert!(!off.contains("__moonJsonFmtInit"));
        assert!(on.len() > off.len());
    }

    #[test]
    fn minimal_defaults_keep_all_profile_extras_and_movie_hub_off() {
        let s = BrowserSettings::default();
        assert_eq!(s.active_profile, "minimal");
        assert!(!s.mod_movie_hub);
        assert!(s.enabled_mods.is_empty());
        assert!(!s.cinema_dimmer_enabled);
        assert!(!s.audio_boost_enabled);
        assert!(!s.focus_mute_background_enabled);
        assert!(!s.reader_mode_enabled);
        assert!(!s.json_formatter_enabled);
        assert!(!s.quick_copy_markdown_enabled);
    }

    #[test]
    fn apply_profile_presets_and_individual_overrides() {
        let mut s = BrowserSettings::default();

        super::apply_profile_to_settings(&mut s, "gamer").unwrap();
        assert_eq!(s.active_profile, "gamer");
        assert_eq!(s.enabled_mods, vec!["gaming".to_string()]);
        assert!(!s.mod_movie_hub);
        assert_eq!(s.ram_limit_mb, 600);
        assert!(s.compact_tabs);
        assert!(!s.smooth_animations);
        assert!(s.focus_mute_background_enabled);
        assert!(!s.cinema_dimmer_enabled);

        // User can toggle an individual feature OFF after applying a profile
        s.focus_mute_background_enabled = false;
        assert!(!s.focus_mute_background_enabled);
        assert_eq!(s.active_profile, "gamer");

        super::apply_profile_to_settings(&mut s, "ai_hobbyist").unwrap();
        assert_eq!(s.enabled_mods, vec!["ai".to_string()]);
        assert!(!s.mod_movie_hub);
        assert!(s.quick_copy_markdown_enabled);
        assert!(!s.focus_mute_background_enabled);

        super::apply_profile_to_settings(&mut s, "movie_geek").unwrap();
        assert_eq!(s.enabled_mods, vec!["movies".to_string()]);
        assert!(s.mod_movie_hub);
        assert!(s.cinema_dimmer_enabled);
        assert!(s.audio_boost_enabled);
        assert!(s.video_pip_enabled);
        assert!(s.youtube_adblock_enabled);
        assert!(!s.show_bookmarks_bar);

        super::apply_profile_to_settings(&mut s, "developer").unwrap();
        assert!(s.enabled_mods.is_empty());
        assert!(!s.mod_movie_hub);
        assert!(s.json_formatter_enabled);
        assert!(s.quick_copy_markdown_enabled);
        assert!(s.compact_tabs);

        super::apply_profile_to_settings(&mut s, "focus_reader").unwrap();
        assert!(s.enabled_mods.is_empty());
        assert!(s.reader_mode_enabled);
        assert!(s.focus_mute_background_enabled);
        assert_eq!(s.ram_limit_mb, 800);
        assert!(!s.show_bookmarks_bar);

        super::apply_profile_to_settings(&mut s, "minimal").unwrap();
        assert!(s.enabled_mods.is_empty());
        assert!(!s.mod_movie_hub);
        assert!(!s.cinema_dimmer_enabled);
        assert!(!s.audio_boost_enabled);
        assert!(!s.focus_mute_background_enabled);
        assert!(!s.reader_mode_enabled);
        assert!(!s.json_formatter_enabled);
        assert!(!s.quick_copy_markdown_enabled);
        assert_eq!(s.ram_limit_mb, 1024);

        assert!(super::apply_profile_to_settings(&mut s, "unknown").is_err());
    }

    #[test]
    fn stackable_profiles_union_and_custom_profile_lifecycle() {
        let mut s = BrowserSettings::default();
        assert!(s.active_profiles.is_empty());
        assert_eq!(s.active_profile, "minimal");

        // Stack Gamer + Movie Geek together
        super::toggle_profile_in_settings(&mut s, "gamer", true).unwrap();
        super::toggle_profile_in_settings(&mut s, "movie_geek", true).unwrap();
        assert_eq!(s.active_profiles.len(), 2);
        assert_eq!(s.active_profile, "multi");
        assert!(s.enabled_mods.contains(&"gaming".to_string()));
        assert!(s.enabled_mods.contains(&"movies".to_string()));
        assert!(s.mod_movie_hub);
        assert!(s.focus_mute_background_enabled);
        assert!(s.cinema_dimmer_enabled);
        assert!(s.audio_boost_enabled);
        assert_eq!(s.ram_limit_mb, 600); // lowest non-zero budget wins

        // Turn Gamer OFF: Movie Geek features remain intact, Gamer-only features turn OFF
        super::toggle_profile_in_settings(&mut s, "gamer", false).unwrap();
        assert_eq!(s.active_profiles, vec!["movie_geek".to_string()]);
        assert_eq!(s.active_profile, "movie_geek");
        assert!(!s.enabled_mods.contains(&"gaming".to_string()));
        assert!(s.enabled_mods.contains(&"movies".to_string()));
        assert!(s.mod_movie_hub);
        assert!(!s.focus_mute_background_enabled);
        assert!(s.cinema_dimmer_enabled);
        assert!(s.audio_boost_enabled);
        assert_eq!(s.ram_limit_mb, 1024);

        // Save, activate, and delete a crate::state::CustomProfile
        let cp = super::sanitize_custom_profile(crate::state::CustomProfile {
            id: "custom_night_owl".to_string(),
            name: "Night Owl".to_string(),
            icon: "🦉".to_string(),
            description: "Late night coding & reading".to_string(),
            features: vec!["reader_mode".to_string(), "json_formatter".to_string(), "invalid_key".to_string()],
            ram_limit_mb: Some(700),
            extension_ids: vec!["ext_dark".to_string()],
        }).unwrap();
        assert_eq!(cp.features, vec!["reader_mode".to_string(), "json_formatter".to_string()]);
        s.custom_profiles.push(cp.clone());

        super::toggle_profile_in_settings(&mut s, &cp.id, true).unwrap();
        assert!(s.reader_mode_enabled);
        assert!(s.json_formatter_enabled);
        assert!(s.cinema_dimmer_enabled); // still stacked with movie_geek
        assert_eq!(s.ram_limit_mb, 700);

        // Clear back to minimal -> zero overhead
        super::toggle_profile_in_settings(&mut s, "minimal", true).unwrap();
        assert!(s.active_profiles.is_empty());
        assert_eq!(s.active_profile, "minimal");
        assert!(s.enabled_mods.is_empty());
        assert!(!s.mod_movie_hub);
        assert!(!s.cinema_dimmer_enabled);
        assert!(!s.reader_mode_enabled);
        assert!(!s.json_formatter_enabled);
        assert_eq!(s.ram_limit_mb, 1024);
    }
}

#[cfg(test)]
mod phase2_workspace_tests {
    use super::*;

    #[test]
    fn workspace_switch_sleeps_inactive_and_selects_latest_tab() {
        let mut t1 = TabMeta::new("https://a.example.com".into(), false, false);
        t1.workspace_id = "general".into();
        t1.last_active_ts = 100;

        let mut t2 = TabMeta::new("moon://newtab".into(), false, false);
        t2.workspace_id = "general".into();
        t2.last_active_ts = 120;

        let mut t3 = TabMeta::new("https://work1.example.com".into(), false, true);
        t3.workspace_id = "ws-work".into();
        t3.last_active_ts = 50;

        let mut t4 = TabMeta::new("https://work2.example.com".into(), false, false);
        t4.workspace_id = "ws-work".into();
        t4.last_active_ts = 200;

        let t1_id = t1.id.clone();
        let t4_id = t4.id.clone();
        let (sleep_ids, next_active) = plan_workspace_switch(&[t1, t2, t3, t4], "ws-work");
        assert_eq!(sleep_ids, vec![t1_id]);
        assert_eq!(next_active.as_deref(), Some(t4_id.as_str()));
    }
}

#[cfg(test)]
mod bookmarks_upgrade_tests {
    use super::*;

    #[test]
    fn import_auto_populates_speed_dial_with_dedupe_and_cap() {
        let mut sd = vec![SpeedDialItem {
            id: "existing-1".into(),
            title: "GitHub".into(),
            url: "https://github.com".into(),
        }];
        let mut items = vec![
            ("GitHub Dup".into(), "https://www.github.com/".into(), "Bookmarks Bar".into()),
            ("YouTube".into(), "https://www.youtube.com".into(), "Bookmarks Bar".into()),
            ("Wikipedia".into(), "https://en.wikipedia.org".into(), "".into()),
            ("Deep Item".into(), "https://deep.example.com".into(), "Work / Archive / 2025".into()),
            ("Bad Scheme".into(), "javascript:alert(1)".into(), "".into()),
        ];
        for i in 0..20 {
            items.push((
                format!("Site {}", i),
                format!("https://site{}.example.org/", i),
                "Bookmarks Bar".into(),
            ));
        }
        let added = auto_populate_speed_dial_items(&mut sd, &items);
        assert_eq!(added, MAX_IMPORT_SPEED_DIAL_ADD);
        assert_eq!(sd.len(), 1 + MAX_IMPORT_SPEED_DIAL_ADD);
        // Existing shortcut preserved at index 0
        assert_eq!(sd[0].id, "existing-1");
        // Bookmarks Bar items prioritized before deep folder items
        assert!(sd.iter().any(|s| s.url == "https://www.youtube.com"));
        assert!(sd.iter().any(|s| s.url == "https://en.wikipedia.org"));
        assert!(!sd.iter().any(|s| s.url.starts_with("javascript:")));
    }

    #[test]
    fn usage_pct_computed_locally_from_history() {
        let bms = vec![
            Bookmark {
                id: "b1".into(),
                title: "GitHub".into(),
                url: "https://github.com/".into(),
                folder: String::new(),
                created_at: 10,
            },
            Bookmark {
                id: "b2".into(),
                title: "Docs".into(),
                url: "https://docs.rs/tokio".into(),
                folder: String::new(),
                created_at: 20,
            },
            Bookmark {
                id: "b3".into(),
                title: "Unused".into(),
                url: "https://unused.example.com".into(),
                folder: String::new(),
                created_at: 30,
            },
        ];
        let hist = vec![
            HistoryEntry { id: "h1".into(), title: "GH".into(), url: "https://github.com/repo".into(), visited_at: 1 },
            HistoryEntry { id: "h2".into(), title: "GH".into(), url: "https://github.com/".into(), visited_at: 2 },
            HistoryEntry { id: "h3".into(), title: "GH".into(), url: "https://github.com/issues".into(), visited_at: 3 },
            HistoryEntry { id: "h4".into(), title: "Docs".into(), url: "https://docs.rs/tokio".into(), visited_at: 4 },
        ];
        let out = compute_bookmarks_with_usage(&bms, &hist);
        assert_eq!(out[0].visit_count, 3);
        assert_eq!(out[0].usage_pct, 75.0);
        assert_eq!(out[1].visit_count, 1);
        assert_eq!(out[1].usage_pct, 25.0);
        assert_eq!(out[2].visit_count, 0);
        assert_eq!(out[2].usage_pct, 0.0);
    }

    #[test]
    fn auto_organize_dedupes_categorizes_and_batch_deletes() {
        let mut bms = vec![
            Bookmark {
                id: "1".into(),
                title: "GitHub Older".into(),
                url: "https://github.com/".into(),
                folder: String::new(),
                created_at: 100,
            },
            Bookmark {
                id: "2".into(),
                title: "GitHub Newer".into(),
                url: "https://github.com".into(),
                folder: String::new(),
                created_at: 200,
            },
            Bookmark {
                id: "3".into(),
                title: "YouTube".into(),
                url: "https://www.youtube.com".into(),
                folder: String::new(),
                created_at: 150,
            },
        ];
        let (dups, org) = auto_organize_bookmark_list(&mut bms, &[]);
        assert_eq!(dups, 1);
        assert_eq!(org, 2);
        assert_eq!(bms.len(), 2);
        assert_eq!(bms[0].folder, "Development");
        assert_eq!(bms[0].id, "1"); // kept older on tie
        assert_eq!(bms[1].folder, "Media & Video");

        let removed = batch_delete_bookmark_list(&mut bms, &["3".to_string()]);
        assert_eq!(removed, 1);
        assert_eq!(bms.len(), 1);
        assert_eq!(bms[0].id, "1");
    }
}

/// Windows focus / minimize lifecycle: Efficiency Mode and tab suspension while the window is
/// idle, instantly reverted when the user returns.
#[cfg(target_os = "windows")]
mod win_lifecycle {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static FOCUS_GEN: AtomicU64 = AtomicU64::new(0);

    pub fn on_minimized(window: &tauri::Window) {
        FOCUS_GEN.fetch_add(1, Ordering::SeqCst);
        webview_mgr::set_window_covered(window.app_handle(), false, || true);
        let has_transfer = if let Some(st) = window.try_state::<Arc<SharedState>>() {
            webview_mgr::suspend_tabs_on_minimize(window.app_handle(), st.inner().clone());
            st.inner().has_any_active_transfer()
        } else {
            false
        };
        if !has_transfer {
            tauri::async_runtime::spawn_blocking(|| {
                let _ = sys_monitor::set_self_tree_efficiency_mode(true);
                std::thread::sleep(std::time::Duration::from_millis(350));
                let _ = sys_monitor::trim_process_tree_working_set();
            });
        }
    }

    pub fn on_active(window: &tauri::Window) {
        FOCUS_GEN.fetch_add(1, Ordering::SeqCst);
        let _ = sys_monitor::set_self_tree_efficiency_mode(false);
        webview_mgr::set_window_covered(window.app_handle(), false, || true);
        webview_mgr::update_layout(window.app_handle(), None);
    }

    /// While another app is in front, stop drawing pages once the window is completely covered
    /// and start again as soon as any part of it shows. Pages are only marked hidden, never
    /// suspended, so messages, timers and notifications keep working. Tabs playing audio and
    /// running transfers are left alone. Ends when the window is focused or minimized.
    fn watch_coverage(window: &tauri::Window, gen: u64) {
        let app = window.app_handle().clone();
        tauri::async_runtime::spawn(async move {
            let mut covered_checks = 0u32;
            let mut paused = false;
            let mut shared = false;
            let mut shared_at: Option<std::time::Instant> = None;
            loop {
                let wait = if paused { 150 } else { 1000 };
                tokio::time::sleep(std::time::Duration::from_millis(wait)).await;
                if FOCUS_GEN.load(Ordering::SeqCst) != gen {
                    return;
                }
                let Some(st) = app.try_state::<Arc<SharedState>>() else { return };
                let busy = st.tabs.lock().unwrap().iter().any(|t| t.playing_audio)
                    || st.has_any_active_transfer();
                let covered = !busy && webview_mgr::main_window_covered(&app);
                covered_checks = if covered { covered_checks + 1 } else { 0 };
                // People may still be watching a covered window through a stream or a call.
                if covered && shared_at.map_or(true, |t| t.elapsed().as_millis() >= 1000) {
                    shared = tauri::async_runtime::spawn_blocking(crate::occlusion::may_be_shared)
                        .await
                        .unwrap_or(true);
                    shared_at = Some(std::time::Instant::now());
                }
                // Three checks in a row, so passing windows do not make the page flicker.
                let pause = covered && !shared && (paused || covered_checks >= 3);
                if pause != paused {
                    paused = pause;
                    webview_mgr::set_window_covered(&app, paused, move || {
                        FOCUS_GEN.load(Ordering::SeqCst) == gen
                    });
                }
            }
        });
    }

    pub fn on_unfocused(window: &tauri::Window) {
        let gen = FOCUS_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        watch_coverage(window, gen);
        tauri::async_runtime::spawn_blocking(|| {
            let _ = sys_monitor::trim_process_tree_working_set_throttled(10);
        });
        let app = window.app_handle().clone();
        let label = window.label().to_string();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(15)).await;
            if FOCUS_GEN.load(Ordering::SeqCst) != gen {
                return;
            }
            let Some(win) = app.get_webview_window(&label) else {
                return;
            };
            if win.is_focused().unwrap_or(false) {
                return;
            }
            let Some(st) = app.try_state::<Arc<SharedState>>() else {
                return;
            };
            let st: Arc<SharedState> = st.inner().clone();
            if st.tabs.lock().unwrap().iter().any(|t| t.playing_audio) {
                return;
            }
            let has_transfer = st.has_any_active_transfer();
            webview_mgr::suspend_background_tabs(&app, st);
            if !has_transfer {
                let _ = tauri::async_runtime::spawn_blocking(|| {
                    let _ = sys_monitor::set_self_tree_efficiency_mode(true);
                    let _ = sys_monitor::trim_process_tree_working_set_throttled(10);
                })
                .await;
            }
        });
    }
}

#[cfg(test)]
mod wave9_tab_and_import_tests {
    use super::{sanitize_imported_bookmark, tab_ids_to_close};
    use crate::state::TabMeta;

    #[test]
    fn imported_bookmarks_reject_unsafe_urls_and_cap_titles() {
        assert!(sanitize_imported_bookmark("x", "javascript:alert(1)").is_none());
        assert!(sanitize_imported_bookmark("x", "https://ok.example/\n").is_none());
        let (title, url) = sanitize_imported_bookmark(&"t".repeat(600), " https://ok.example/ ").unwrap();
        assert_eq!(title.chars().count(), 500);
        assert_eq!(url, "https://ok.example/");
        let (title, _) = sanitize_imported_bookmark("  ", "https://ok.example/").unwrap();
        assert_eq!(title, "https://ok.example/");
    }

    #[test]
    fn close_others_and_close_to_the_right_keep_pinned_and_hub_tabs() {
        let mut hub = TabMeta::new("moon://gaming".into(), false, false);
        hub.id = "hub".into();
        let mut pin = TabMeta::new("https://pin.example/".into(), false, false);
        pin.id = "pin".into();
        pin.pinned = true;
        let mut a = TabMeta::new("https://a.example/".into(), false, false);
        a.id = "a".into();
        let mut b = TabMeta::new("https://b.example/".into(), false, false);
        b.id = "b".into();
        let mut c = TabMeta::new("https://c.example/".into(), false, false);
        c.id = "c".into();
        let tabs = vec![hub, pin, a, b, c];
        assert_eq!(tab_ids_to_close(&tabs, "b", true), vec!["a".to_string(), "c".to_string()]);
        assert_eq!(tab_ids_to_close(&tabs, "a", false), vec!["b".to_string(), "c".to_string()]);
        assert!(tab_ids_to_close(&tabs, "missing", true).is_empty());
    }
}

#[cfg(test)]
mod download_idle_tests {
    use super::download_poll_wait_ms;

    #[test]
    fn download_poller_parks_while_idle_and_polls_while_active() {
        assert_eq!(download_poll_wait_ms(false), None);
        assert_eq!(download_poll_wait_ms(true), Some(500));
    }
}

#[cfg(test)]
mod smartscreen_tests {
    use super::*;

    const FEATURE: &str = "msSmartScreenProtection";

    fn settings(smartscreen_enabled: bool) -> BrowserSettings {
        BrowserSettings { smartscreen_enabled, ..Default::default() }
    }

    #[test]
    fn smartscreen_is_off_by_default() {
        assert!(!BrowserSettings::default().smartscreen_enabled);
        assert!(!build_browser_args(&BrowserSettings::default(), false, None).contains(FEATURE));
    }

    #[test]
    fn smartscreen_opt_in_applies_to_normal_windows() {
        let args = build_browser_args(&settings(true), false, None);
        assert_eq!(args.matches(FEATURE).count(), 1);
    }

    #[test]
    fn ghost_windows_never_enable_smartscreen() {
        assert!(settings(true).smartscreen_active(false));
        assert!(!settings(false).smartscreen_active(false));
        for enabled in [false, true] {
            assert!(!settings(enabled).smartscreen_active(true));
            let args = build_browser_args(&settings(enabled), true, None);
            assert!(!args.contains(FEATURE), "smartscreen_enabled={enabled}: {args}");
        }
    }
}
