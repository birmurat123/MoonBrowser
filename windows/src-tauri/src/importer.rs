//! One-click local multi-browser importer (Windows & Linux, zero network, read-only source access).
//! Supports Chromium-family and Firefox-family profiles, lazy dynamic SQLite loading (`sqlite_dyn`),
//! Chromium DPAPI + AES-256-GCM (v10/v11) with v20 app-bound fallback, and Firefox NSS key4.db.
//! Real browser names are returned ONLY for the Import screen.

use aes_gcm::aead::Aead;
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;
use zeroize::{Zeroize, Zeroizing};

use crate::nss_crypto::{decrypt_firefox_login_field, decrypt_nss_pbe};
use crate::sqlite_dyn::SqliteReadOnly;
use crate::state::{AutofillEntry, ImportedSearchEngine};

pub const MAX_MULTI_IMPORT_PROFILES: usize = 5;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AvailableDataTypes {
    pub bookmarks: bool,
    pub history: bool,
    pub passwords: bool,
    pub tabs: bool,
    pub autofill: bool,
    pub search_engines: bool,
    pub cookies: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectedBrowserSource {
    pub id: String,
    pub browser_name: String,
    pub browser_key: String, // "chrome" | "edge" | "brave" | "opera" | "operagx" | "vivaldi" | "chromium" | "arc" | "firefox" | "librewolf" | "waterfox" | "zen"
    pub profile_name: String,
    pub family: String, // "chromium" | "firefox"
    pub export_passwords_url: String,
    pub available: AvailableDataTypes,
    // Legacy compatibility fields
    pub label: String,
    pub profile_hint: String,
    pub kind: String,
    pub bookmark_count: usize,
    #[serde(skip_serializing)]
    pub profile_dir: PathBuf,
    #[serde(skip_serializing)]
    pub user_data_dir: PathBuf,
    #[serde(skip_serializing)]
    pub path: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportOptions {
    pub bookmarks: bool,
    pub history: bool,
    pub passwords: bool,
    pub tabs: bool,
    pub autofill: bool,
    pub search_engines: bool,
    pub cookies: bool,
}

impl Default for ImportOptions {
    fn default() -> Self {
        Self {
            bookmarks: true,
            history: true,
            passwords: true,
            tabs: true,
            autofill: true,
            search_engines: true,
            cookies: false, // Default OFF per privacy spec
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportResult {
    pub imported: usize,
    pub skipped_duplicates: usize,
    pub total_found: usize,
    #[serde(default)]
    pub speed_dial_added: usize,
}

#[derive(Debug, Clone)]
pub struct ImportedBookmark {
    pub title: String,
    pub url: String,
    pub folder: String,
}

#[derive(Debug, Clone)]
pub struct ImportedHistory {
    pub title: String,
    pub url: String,
    pub visited_at: i64,
}

#[derive(Debug, Clone)]
pub struct ImportedPassword {
    pub origin: String,
    pub username: String,
    pub password: String,
    pub notes: String,
    pub totp_secret: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone)]
pub struct ImportedTab {
    pub url: String,
    pub title: String,
    pub pinned: bool,
}

#[derive(Debug, Clone)]
pub struct ImportedCookie {
    pub host: String,
    pub name: String,
    pub value: String,
    pub path: String,
    pub expires_utc: i64,
    pub is_secure: bool,
    pub is_http_only: bool,
}

/// Parse a CDP `Network.getAllCookies` payload into bounded cookie records.
pub fn parse_cdp_cookies(json: &str) -> Vec<ImportedCookie> {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    let Some(arr) = val.get("cookies").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for c in arr.iter().take(4000) {
        let name = c.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let value = c.get("value").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let host = c
            .get("domain")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim_start_matches('.')
            .to_string();
        if name.is_empty() || host.is_empty() || name.len() > 256 || host.len() > 253 || value.len() > 4096 {
            continue;
        }
        out.push(ImportedCookie {
            host,
            name,
            value,
            path: c.get("path").and_then(|v| v.as_str()).unwrap_or("/").to_string(),
            expires_utc: c.get("expires").and_then(|v| v.as_f64()).unwrap_or(0.0) as i64,
            is_secure: c.get("secure").and_then(|v| v.as_bool()).unwrap_or(false),
            is_http_only: c.get("httpOnly").and_then(|v| v.as_bool()).unwrap_or(false),
        });
    }
    out
}

#[derive(Debug, Default)]
pub struct ExtractedBrowserData {
    pub bookmarks: Vec<ImportedBookmark>,
    pub history: Vec<ImportedHistory>,
    pub passwords: Vec<ImportedPassword>,
    pub tabs: Vec<ImportedTab>,
    pub autofill: Vec<AutofillEntry>,
    pub search_engines: Vec<ImportedSearchEngine>,
    pub cookies: Vec<ImportedCookie>,
    pub v20_locked_passwords: usize,
    pub locked_files: Vec<String>,
    pub needs_firefox_primary_password: bool,
    pub password_note: Option<String>,
}

/// Private temporary directory that overwrites sensitive copied databases with zeros and deletes
/// all temporary copies immediately on drop.
struct TempImportDir {
    dir: PathBuf,
    sensitive_files: Vec<PathBuf>,
}

impl TempImportDir {
    fn new() -> Result<Self, String> {
        let dir = std::env::temp_dir().join(format!("moon-imp-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).map_err(|e| format!("Temp dir error: {}", e))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
        }
        Ok(Self {
            dir,
            sensitive_files: Vec::new(),
        })
    }

    fn copy_sqlite(&mut self, src: &Path, tag: &str, sensitive: bool) -> Result<PathBuf, SqlCopyErr> {
        if !src.is_file() {
            return Err(SqlCopyErr::Missing);
        }
        let dst = self.dir.join(format!("{}.sqlite", tag));
        if let Err(e) = fs::copy(src, &dst) {
            if e.kind() == std::io::ErrorKind::PermissionDenied
                || e.raw_os_error() == Some(32)
                || e.raw_os_error() == Some(33)
            {
                return Err(SqlCopyErr::Locked);
            }
            return Err(SqlCopyErr::Other(e.to_string()));
        }
        if sensitive {
            self.sensitive_files.push(dst.clone());
        }
        // Copy optional WAL / SHM sidecars so live WAL-mode browsers reflect latest data
        for ext in ["-wal", "-shm"] {
            let sidecar_src = PathBuf::from(format!("{}{}", src.to_string_lossy(), ext));
            if sidecar_src.is_file() {
                let sidecar_dst = PathBuf::from(format!("{}{}", dst.to_string_lossy(), ext));
                if fs::copy(&sidecar_src, &sidecar_dst).is_ok() && sensitive {
                    self.sensitive_files.push(sidecar_dst);
                }
            }
        }
        Ok(dst)
    }
}

impl Drop for TempImportDir {
    fn drop(&mut self) {
        // Zero-overwrite any sensitive copied DBs (Login Data, key4.db, Cookies) before deleting
        for f in &self.sensitive_files {
            if let Ok(meta) = fs::metadata(f) {
                let len = (meta.len() as usize).min(16 * 1024 * 1024);
                if len > 0 {
                    let zeros = vec![0u8; len];
                    let _ = fs::write(f, &zeros);
                }
            }
            let _ = fs::remove_file(f);
        }
        let _ = fs::remove_dir_all(&self.dir);
    }
}

enum SqlCopyErr {
    Missing,
    Locked,
    #[allow(dead_code)]
    Other(String),
}

// --- Auto-Detection of Installed Browsers & Profiles (Windows + Linux) ---

struct ChromiumVendor {
    name: &'static str,
    key: &'static str,
    export_url: &'static str,
    user_data_dir: PathBuf,
    flat_profile: bool,
}

struct FirefoxVendor {
    name: &'static str,
    key: &'static str,
    base_dir: PathBuf,
}

pub fn detect_local_bookmark_sources() -> Vec<DetectedBrowserSource> {
    let mut found = Vec::new();
    let mut seen_dirs: HashSet<PathBuf> = HashSet::new();
    let mut idx = 0usize;

    let chromium_vendors = collect_chromium_vendors();
    for v in chromium_vendors {
        if !v.user_data_dir.is_dir() {
            continue;
        }
        let friendly_names = read_chromium_profile_names(&v.user_data_dir);
        let mut candidates: Vec<(PathBuf, String)> = Vec::new();
        if v.flat_profile {
            // Some Chromium-family vendors store profile files directly in root OR inside Default/
            let def_dir = v.user_data_dir.join("Default");
            if def_dir.is_dir() && has_any_chromium_data(&def_dir) {
                candidates.push((def_dir, "Default".to_string()));
            }
            if has_any_chromium_data(&v.user_data_dir) {
                candidates.push((v.user_data_dir.clone(), "Default".to_string()));
            }
        } else {
            let def_dir = v.user_data_dir.join("Default");
            if def_dir.is_dir() {
                let label = friendly_names
                    .get("Default")
                    .cloned()
                    .unwrap_or_else(|| "Default".to_string());
                candidates.push((def_dir, label));
            }
            // Scan all directories in User Data matching Profile N or listed in Local State
            if let Ok(entries) = fs::read_dir(&v.user_data_dir) {
                let mut subdirs: Vec<(String, PathBuf)> = entries
                    .flatten()
                    .filter_map(|e| {
                        let p = e.path();
                        if !p.is_dir() {
                            return None;
                        }
                        let name = e.file_name().to_string_lossy().to_string();
                        if name == "Default" {
                            return None;
                        }
                        if name.starts_with("Profile ") || friendly_names.contains_key(&name) {
                            Some((name, p))
                        } else {
                            None
                        }
                    })
                    .collect();
                subdirs.sort_by(|a, b| a.0.cmp(&b.0));
                for (dir_name, p) in subdirs {
                    let label = friendly_names.get(&dir_name).cloned().unwrap_or(dir_name);
                    candidates.push((p, label));
                }
            }
        }

        for (prof_dir, prof_label) in candidates {
            if !seen_dirs.insert(prof_dir.clone()) {
                continue;
            }
            let avail = probe_chromium_available(&prof_dir);
            if !(avail.bookmarks
                || avail.history
                || avail.passwords
                || avail.tabs
                || avail.autofill
                || avail.search_engines
                || avail.cookies)
            {
                continue;
            }
            idx += 1;
            let bm_path = prof_dir.join("Bookmarks");
            let bm_count = if bm_path.is_file() {
                parse_chromium_bookmarks_file(&bm_path)
                    .map(|v| v.len())
                    .unwrap_or(0)
            } else {
                0
            };
            found.push(DetectedBrowserSource {
                id: format!("src-{}-{}", v.key, idx),
                browser_name: v.name.to_string(),
                browser_key: v.key.to_string(),
                profile_name: prof_label.clone(),
                family: "chromium".to_string(),
                export_passwords_url: v.export_url.to_string(),
                available: avail,
                label: v.name.to_string(),
                profile_hint: prof_label,
                kind: "chromium".to_string(),
                bookmark_count: bm_count,
                profile_dir: prof_dir,
                user_data_dir: v.user_data_dir.clone(),
                path: bm_path,
            });
        }
    }

    let firefox_vendors = collect_firefox_vendors();
    for fv in firefox_vendors {
        if !fv.base_dir.is_dir() {
            continue;
        }
        let profiles = parse_firefox_profiles_ini(&fv.base_dir);
        for (prof_name, prof_dir) in profiles {
            if !prof_dir.is_dir() || !seen_dirs.insert(prof_dir.clone()) {
                continue;
            }
            let avail = probe_firefox_available(&prof_dir);
            if !(avail.bookmarks
                || avail.history
                || avail.passwords
                || avail.tabs
                || avail.autofill
                || avail.search_engines
                || avail.cookies)
            {
                continue;
            }
            idx += 1;
            let newest_bm = newest_firefox_bookmark_backup(&prof_dir);
            let bm_count = newest_bm
                .as_ref()
                .and_then(|p| parse_firefox_bookmarks_file(p).ok())
                .map(|v| v.len())
                .unwrap_or(0);
            found.push(DetectedBrowserSource {
                id: format!("src-{}-{}", fv.key, idx),
                browser_name: fv.name.to_string(),
                browser_key: fv.key.to_string(),
                profile_name: prof_name.clone(),
                family: "firefox".to_string(),
                export_passwords_url: "about:logins".to_string(),
                available: avail,
                label: fv.name.to_string(),
                profile_hint: prof_name,
                kind: "firefox".to_string(),
                bookmark_count: bm_count,
                profile_dir: prof_dir.clone(),
                user_data_dir: fv.base_dir.clone(),
                path: newest_bm.unwrap_or_else(|| prof_dir.join("places.sqlite")),
            });
        }
    }

    found
}

fn collect_chromium_vendors() -> Vec<ChromiumVendor> {
    let mut out = Vec::new();
    #[cfg(target_os = "windows")]
    {
        if let Some(la) = dirs::data_local_dir() {
            out.push(ChromiumVendor {
                name: "Google Chrome",
                key: "chrome",
                export_url: "chrome://password-manager/settings",
                user_data_dir: la.join("Google").join("Chrome").join("User Data"),
                flat_profile: false,
            });
            out.push(ChromiumVendor {
                name: "Microsoft Edge",
                key: "edge",
                export_url: "edge://wallet/passwords",
                user_data_dir: la.join("Microsoft").join("Edge").join("User Data"),
                flat_profile: false,
            });
            out.push(ChromiumVendor {
                name: "Brave",
                key: "brave",
                export_url: "brave://password-manager/settings",
                user_data_dir: la.join("BraveSoftware").join("Brave-Browser").join("User Data"),
                flat_profile: false,
            });
            out.push(ChromiumVendor {
                name: "Vivaldi",
                key: "vivaldi",
                export_url: "vivaldi://password-manager/settings",
                user_data_dir: la.join("Vivaldi").join("User Data"),
                flat_profile: false,
            });
            out.push(ChromiumVendor {
                name: "Chromium",
                key: "chromium",
                export_url: "chrome://password-manager/settings",
                user_data_dir: la.join("Chromium").join("User Data"),
                flat_profile: false,
            });
            // Arc on Windows (MSIX package or LocalAppData\Arc)
            let arc_direct = la.join("Arc").join("User Data");
            if arc_direct.is_dir() {
                out.push(ChromiumVendor {
                    name: "Arc",
                    key: "arc",
                    export_url: "chrome://password-manager/settings",
                    user_data_dir: arc_direct,
                    flat_profile: false,
                });
            } else if let Ok(pkgs) = fs::read_dir(la.join("Packages")) {
                for ent in pkgs.flatten() {
                    let n = ent.file_name().to_string_lossy().to_string();
                    if n.starts_with("TheBrowserCompany.Arc_") {
                        let ud = ent
                            .path()
                            .join("LocalCache")
                            .join("Local")
                            .join("Arc")
                            .join("User Data");
                        if ud.is_dir() {
                            out.push(ChromiumVendor {
                                name: "Arc",
                                key: "arc",
                                export_url: "chrome://password-manager/settings",
                                user_data_dir: ud,
                                flat_profile: false,
                            });
                            break;
                        }
                    }
                }
            }
        }
        if let Some(ra) = dirs::config_dir() {
            out.push(ChromiumVendor {
                name: "Opera",
                key: "opera",
                export_url: "opera://password-manager/settings",
                user_data_dir: ra.join("Opera Software").join("Opera Stable"),
                flat_profile: true,
            });
            out.push(ChromiumVendor {
                name: "Opera GX",
                key: "operagx",
                export_url: "opera://password-manager/settings",
                user_data_dir: ra.join("Opera Software").join("Opera GX Stable"),
                flat_profile: true,
            });
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(cfg) = dirs::config_dir() {
            out.push(ChromiumVendor {
                name: "Google Chrome",
                key: "chrome",
                export_url: "chrome://password-manager/settings",
                user_data_dir: cfg.join("google-chrome"),
                flat_profile: false,
            });
            out.push(ChromiumVendor {
                name: "Chromium",
                key: "chromium",
                export_url: "chrome://password-manager/settings",
                user_data_dir: cfg.join("chromium"),
                flat_profile: false,
            });
            out.push(ChromiumVendor {
                name: "Brave",
                key: "brave",
                export_url: "brave://password-manager/settings",
                user_data_dir: cfg.join("BraveSoftware").join("Brave-Browser"),
                flat_profile: false,
            });
            out.push(ChromiumVendor {
                name: "Microsoft Edge",
                key: "edge",
                export_url: "edge://wallet/passwords",
                user_data_dir: cfg.join("microsoft-edge"),
                flat_profile: false,
            });
            out.push(ChromiumVendor {
                name: "Vivaldi",
                key: "vivaldi",
                export_url: "vivaldi://password-manager/settings",
                user_data_dir: cfg.join("vivaldi"),
                flat_profile: false,
            });
            out.push(ChromiumVendor {
                name: "Opera",
                key: "opera",
                export_url: "opera://password-manager/settings",
                user_data_dir: cfg.join("opera"),
                flat_profile: true,
            });
        }
    }
    out
}

fn collect_firefox_vendors() -> Vec<FirefoxVendor> {
    let mut out = Vec::new();
    #[cfg(target_os = "windows")]
    if let Some(ra) = dirs::config_dir() {
        out.push(FirefoxVendor {
            name: "Mozilla Firefox",
            key: "firefox",
            base_dir: ra.join("Mozilla").join("Firefox"),
        });
        out.push(FirefoxVendor {
            name: "LibreWolf",
            key: "librewolf",
            base_dir: ra.join("librewolf"),
        });
        out.push(FirefoxVendor {
            name: "Waterfox",
            key: "waterfox",
            base_dir: ra.join("Waterfox"),
        });
        out.push(FirefoxVendor {
            name: "Zen Browser",
            key: "zen",
            base_dir: ra.join("zen"),
        });
    }
    #[cfg(not(target_os = "windows"))]
    if let Some(home) = dirs::home_dir() {
        out.push(FirefoxVendor {
            name: "Mozilla Firefox",
            key: "firefox",
            base_dir: home.join(".mozilla").join("firefox"),
        });
        out.push(FirefoxVendor {
            name: "LibreWolf",
            key: "librewolf",
            base_dir: home.join(".librewolf"),
        });
        out.push(FirefoxVendor {
            name: "Waterfox",
            key: "waterfox",
            base_dir: home.join(".waterfox"),
        });
        out.push(FirefoxVendor {
            name: "Zen Browser",
            key: "zen",
            base_dir: home.join(".zen"),
        });
    }
    out
}

fn read_chromium_profile_names(user_data_dir: &Path) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Ok(raw) = fs::read_to_string(user_data_dir.join("Local State")) else {
        return map;
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return map;
    };
    if let Some(cache) = val
        .get("profile")
        .and_then(|p| p.get("info_cache"))
        .and_then(|c| c.as_object())
    {
        for (dir_name, info) in cache {
            if let Some(name) = info.get("name").and_then(|n| n.as_str()) {
                let clean = name.trim();
                if !clean.is_empty() {
                    map.insert(dir_name.clone(), clean.to_string());
                }
            }
        }
    }
    map
}

fn has_any_chromium_data(dir: &Path) -> bool {
    dir.join("Bookmarks").is_file()
        || dir.join("History").is_file()
        || dir.join("Login Data").is_file()
        || dir.join("Web Data").is_file()
        || dir.join("Sessions").is_dir()
}

fn probe_chromium_available(dir: &Path) -> AvailableDataTypes {
    AvailableDataTypes {
        bookmarks: dir.join("Bookmarks").is_file(),
        history: dir.join("History").is_file(),
        passwords: dir.join("Login Data").is_file(),
        tabs: dir.join("Sessions").is_dir()
            || dir.join("Current Tabs").is_file()
            || dir.join("Last Tabs").is_file(),
        autofill: dir.join("Web Data").is_file(),
        search_engines: dir.join("Web Data").is_file(),
        cookies: dir.join("Network").join("Cookies").is_file() || dir.join("Cookies").is_file(),
    }
}

fn parse_firefox_profiles_ini(base_dir: &Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    let ini_path = base_dir.join("profiles.ini");
    if let Ok(raw) = fs::read_to_string(&ini_path) {
        let mut cur_name: Option<String> = None;
        let mut cur_path: Option<String> = None;
        let mut is_relative = true;
        let mut in_profile = false;
        let flush = |out: &mut Vec<(String, PathBuf)>,
                     name: &mut Option<String>,
                     path: &mut Option<String>,
                     rel: bool| {
            if let Some(p) = path.take() {
                let resolved = if rel {
                    base_dir.join(p.replace('/', std::path::MAIN_SEPARATOR_STR))
                } else {
                    PathBuf::from(p)
                };
                let label = name.take().unwrap_or_else(|| {
                    resolved
                        .file_name()
                        .map(|f| f.to_string_lossy().to_string())
                        .unwrap_or_else(|| "default".to_string())
                });
                out.push((label, resolved));
            } else {
                name.take();
            }
        };
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                if in_profile {
                    flush(&mut out, &mut cur_name, &mut cur_path, is_relative);
                }
                let sec = &trimmed[1..trimmed.len() - 1];
                in_profile = sec.starts_with("Profile");
                is_relative = true;
                continue;
            }
            if !in_profile {
                continue;
            }
            if let Some((k, v)) = trimmed.split_once('=') {
                match k.trim() {
                    "Name" => cur_name = Some(v.trim().to_string()),
                    "Path" => cur_path = Some(v.trim().to_string()),
                    "IsRelative" => is_relative = v.trim() != "0",
                    _ => {}
                }
            }
        }
        if in_profile {
            flush(&mut out, &mut cur_name, &mut cur_path, is_relative);
        }
    }
    if out.is_empty() {
        let pdir = base_dir.join("Profiles");
        if let Ok(entries) = fs::read_dir(&pdir) {
            for ent in entries.flatten() {
                if ent.path().is_dir() {
                    let n = ent.file_name().to_string_lossy().to_string();
                    out.push((n, ent.path()));
                }
            }
        }
    }
    out
}

fn newest_firefox_bookmark_backup(prof_dir: &Path) -> Option<PathBuf> {
    let bdir = prof_dir.join("bookmarkbackups");
    fs::read_dir(&bdir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("jsonlz4") || e.eq_ignore_ascii_case("json"))
                .unwrap_or(false)
        })
        .max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok())
}

fn probe_firefox_available(dir: &Path) -> AvailableDataTypes {
    AvailableDataTypes {
        bookmarks: dir.join("places.sqlite").is_file() || newest_firefox_bookmark_backup(dir).is_some(),
        history: dir.join("places.sqlite").is_file(),
        passwords: dir.join("logins.json").is_file() && dir.join("key4.db").is_file(),
        tabs: dir.join("sessionstore-backups").join("recovery.jsonlz4").is_file()
            || dir.join("sessionstore-backups").join("previous.jsonlz4").is_file()
            || dir.join("sessionstore.jsonlz4").is_file(),
        autofill: dir.join("formhistory.sqlite").is_file(),
        search_engines: dir.join("search.json.mozlz4").is_file(),
        cookies: dir.join("cookies.sqlite").is_file(),
    }
}

// --- Direct Extraction Entrypoint ---

pub fn extract_from_source(
    source: &DetectedBrowserSource,
    opts: &ImportOptions,
    firefox_primary_password: Option<&str>,
    on_step: &dyn Fn(&str),
) -> Result<ExtractedBrowserData, String> {
    let mut tmp = TempImportDir::new()?;
    let mut out = ExtractedBrowserData::default();
    if source.family == "firefox" {
        extract_firefox(source, opts, firefox_primary_password, &mut tmp, &mut out, on_step);
    } else {
        extract_chromium(source, opts, &mut tmp, &mut out, on_step);
    }
    Ok(out)
}

// --- Chromium Direct Reader ---

fn webkit_us_to_unix_secs(us: i64) -> i64 {
    if us <= 0 {
        return 0;
    }
    (us / 1_000_000) - 11_644_473_600
}

fn read_chromium_aes_key(user_data_dir: &Path) -> Option<Zeroizing<Vec<u8>>> {
    let raw = fs::read_to_string(user_data_dir.join("Local State")).ok()?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let b64 = val.get("os_crypt")?.get("encrypted_key")?.as_str()?;
    let decoded = B64.decode(b64.trim()).ok()?;
    if decoded.len() > 5 && &decoded[..5] == b"DPAPI" {
        let raw_key = crate::vault::dpapi_unprotect(&decoded[5..]).ok()?;
        if raw_key.len() == 32 {
            return Some(Zeroizing::new(raw_key));
        }
    }
    None
}

enum ChromiumSecret {
    Plain(Zeroizing<String>),
    V20Locked,
    Unreadable,
}

fn decrypt_chromium_blob(blob: &[u8], aes_key: Option<&[u8]>) -> ChromiumSecret {
    if blob.is_empty() {
        return ChromiumSecret::Unreadable;
    }
    if blob.len() >= 3 && &blob[..3] == b"v20" {
        return ChromiumSecret::V20Locked;
    }
    if blob.len() > 15 && (&blob[..3] == b"v10" || &blob[..3] == b"v11") {
        let Some(key) = aes_key else {
            return ChromiumSecret::Unreadable;
        };
        let Ok(cipher) = Aes256Gcm::new_from_slice(key) else {
            return ChromiumSecret::Unreadable;
        };
        let nonce = Nonce::from_slice(&blob[3..15]);
        match cipher.decrypt(nonce, &blob[15..]) {
            Ok(mut pt) => {
                let s = String::from_utf8_lossy(&pt).into_owned();
                pt.zeroize();
                return ChromiumSecret::Plain(Zeroizing::new(s));
            }
            Err(_) => return ChromiumSecret::Unreadable,
        }
    }
    // Legacy Windows DPAPI blob
    if let Ok(mut pt) = crate::vault::dpapi_unprotect(blob) {
        let s = String::from_utf8_lossy(&pt).into_owned();
        pt.zeroize();
        return ChromiumSecret::Plain(Zeroizing::new(s));
    }
    // Plaintext fallback (rare Linux unencrypted DB)
    if let Ok(s) = std::str::from_utf8(blob) {
        if !s.is_empty() && !s.chars().any(|c| c.is_control() && c != '\t') {
            return ChromiumSecret::Plain(Zeroizing::new(s.to_string()));
        }
    }
    ChromiumSecret::Unreadable
}

fn extract_chromium(
    src: &DetectedBrowserSource,
    opts: &ImportOptions,
    tmp: &mut TempImportDir,
    out: &mut ExtractedBrowserData,
    on_step: &dyn Fn(&str),
) {
    let aes_key = if opts.passwords || opts.cookies {
        read_chromium_aes_key(&src.user_data_dir)
    } else {
        None
    };

    // 1. Bookmarks (preserving folder hierarchy under source browser root folder)
    if opts.bookmarks {
        on_step("Bookmarks");
        let bm_path = src.profile_dir.join("Bookmarks");
        if bm_path.is_file() {
            if let Ok(raw) = fs::read_to_string(&bm_path) {
                if let Ok(items) = parse_chromium_bookmarks_with_folders(&raw, &src.browser_name) {
                    out.bookmarks = items;
                }
            }
        }
    }

    // 2. History
    if opts.history {
        on_step("History");
        match tmp.copy_sqlite(&src.profile_dir.join("History"), "cr_history", false) {
            Ok(db_path) => {
                if let Ok(db) = SqliteReadOnly::open(&db_path) {
                    if let Ok(rows) = db.query_rows(
                        "SELECT url, title, last_visit_time FROM urls WHERE hidden = 0 ORDER BY last_visit_time DESC LIMIT 2000",
                    ) {
                        for r in rows {
                            let url = r.first().and_then(|v| v.as_str()).unwrap_or("").trim();
                            if !(url.starts_with("http://") || url.starts_with("https://")) {
                                continue;
                            }
                            let title = r.get(1).and_then(|v| v.as_str()).unwrap_or("").trim();
                            let ts = r
                                .get(2)
                                .and_then(|v| v.as_i64())
                                .map(webkit_us_to_unix_secs)
                                .unwrap_or(0);
                            out.history.push(ImportedHistory {
                                title: if title.is_empty() { url.to_string() } else { title.to_string() },
                                url: url.to_string(),
                                visited_at: ts.max(0),
                            });
                        }
                    }
                }
            }
            Err(SqlCopyErr::Locked) => out.locked_files.push("History".to_string()),
            _ => {}
        }
    }

    // 3. Saved Passwords
    if opts.passwords {
        on_step("Passwords");
        match tmp.copy_sqlite(&src.profile_dir.join("Login Data"), "cr_logins", true) {
            Ok(db_path) => {
                if let Ok(db) = SqliteReadOnly::open(&db_path) {
                    let rows = db
                        .query_rows(
                            "SELECT origin_url, action_url, username_value, password_value, date_created, date_password_modified FROM logins WHERE blacklisted_by_user = 0",
                        )
                        .or_else(|_| {
                            db.query_rows(
                                "SELECT origin_url, action_url, username_value, password_value, date_created, date_created FROM logins WHERE blacklisted_by_user = 0",
                            )
                        });
                    if let Ok(rows) = rows {
                        let key_slice = aes_key.as_ref().map(|k| k.as_slice());
                        for r in rows {
                            let origin_raw = r.first().and_then(|v| v.as_str()).unwrap_or("").trim();
                            let action_raw = r.get(1).and_then(|v| v.as_str()).unwrap_or("").trim();
                            let raw_url = if !origin_raw.is_empty() { origin_raw } else { action_raw };
                            if raw_url.is_empty() {
                                continue;
                            }
                            let username = r.get(2).and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                            let Some(pw_blob) = r.get(3).and_then(|v| v.as_blob()) else {
                                continue;
                            };
                            if pw_blob.is_empty() {
                                continue;
                            }
                            let created = r.get(4).and_then(|v| v.as_i64()).map(webkit_us_to_unix_secs).unwrap_or(0);
                            let modified = r.get(5).and_then(|v| v.as_i64()).map(webkit_us_to_unix_secs).unwrap_or(0);
                            let updated_at = created.max(modified).max(0);
                            match decrypt_chromium_blob(pw_blob, key_slice) {
                                ChromiumSecret::Plain(plain) => {
                                    if !plain.is_empty() {
                                        out.passwords.push(ImportedPassword {
                                            origin: normalize_origin_url(raw_url),
                                            username,
                                            password: plain.to_string(),
                                            notes: format!("Imported from {}", src.browser_name),
                                            totp_secret: String::new(),
                                            updated_at,
                                        });
                                    }
                                }
                                ChromiumSecret::V20Locked => {
                                    out.v20_locked_passwords += 1;
                                }
                                ChromiumSecret::Unreadable => {
                                    #[cfg(not(target_os = "windows"))]
                                    {
                                        out.v20_locked_passwords += 1;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Err(SqlCopyErr::Locked) => out.locked_files.push("Login Data".to_string()),
            _ => {}
        }
    }

    // 4. Open / Pinned Tabs (SNSS Sessions)
    if opts.tabs {
        on_step("Open Tabs");
        out.tabs = extract_chromium_session_tabs(&src.profile_dir);
    }

    // 5. Autofill / Addresses & 6. Search Engines (both live in Web Data)
    if opts.autofill || opts.search_engines {
        on_step("Autofill & Search Engines");
        match tmp.copy_sqlite(&src.profile_dir.join("Web Data"), "cr_webdata", false) {
            Ok(db_path) => {
                if let Ok(db) = SqliteReadOnly::open(&db_path) {
                    if opts.autofill {
                        if let Ok(rows) = db.query_rows(
                            "SELECT name, value FROM autofill ORDER BY count DESC LIMIT 300",
                        ) {
                            for r in rows {
                                let name = r.first().and_then(|v| v.as_str()).unwrap_or("").trim();
                                let value = r.get(1).and_then(|v| v.as_str()).unwrap_or("").trim();
                                if !name.is_empty() && !value.is_empty() && value.len() <= 256 {
                                    out.autofill.push(AutofillEntry {
                                        id: Uuid::new_v4().to_string(),
                                        kind: "field".to_string(),
                                        name: name.to_string(),
                                        value: value.to_string(),
                                        label: src.browser_name.clone(),
                                    });
                                }
                            }
                        }
                        if let Ok(rows) = db.query_rows(
                            "SELECT company_name, street_address, city, state, zipcode, country_code FROM autofill_profiles LIMIT 100",
                        ) {
                            for r in rows {
                                let parts: Vec<&str> = (0..6)
                                    .filter_map(|i| r.get(i).and_then(|v| v.as_str()))
                                    .map(|s| s.trim())
                                    .filter(|s| !s.is_empty())
                                    .collect();
                                if !parts.is_empty() {
                                    out.autofill.push(AutofillEntry {
                                        id: Uuid::new_v4().to_string(),
                                        kind: "address".to_string(),
                                        name: "address".to_string(),
                                        value: parts.join(", "),
                                        label: src.browser_name.clone(),
                                    });
                                }
                            }
                        }
                    }
                    if opts.search_engines {
                        if let Ok(rows) = db.query_rows(
                            "SELECT short_name, keyword, url FROM keywords WHERE is_active != 2 LIMIT 100",
                        ) {
                            for r in rows {
                                let name = r.first().and_then(|v| v.as_str()).unwrap_or("").trim();
                                let kw = r.get(1).and_then(|v| v.as_str()).unwrap_or("").trim();
                                let url = r.get(2).and_then(|v| v.as_str()).unwrap_or("").trim();
                                if (url.starts_with("http://") || url.starts_with("https://"))
                                    && (url.contains("{searchTerms}") || url.contains("%s"))
                                {
                                    out.search_engines.push(ImportedSearchEngine {
                                        name: if name.is_empty() { kw.to_string() } else { name.to_string() },
                                        keyword: kw.to_string(),
                                        url: url.replace("{searchTerms}", "%s"),
                                    });
                                }
                            }
                        }
                    }
                }
            }
            Err(SqlCopyErr::Locked) => out.locked_files.push("Web Data".to_string()),
            _ => {}
        }
    }

    // 7. Cookies (Optional, default OFF)
    if opts.cookies {
        on_step("Cookies");
        let ck_src = if src.profile_dir.join("Network").join("Cookies").is_file() {
            src.profile_dir.join("Network").join("Cookies")
        } else {
            src.profile_dir.join("Cookies")
        };
        match tmp.copy_sqlite(&ck_src, "cr_cookies", true) {
            Ok(db_path) => {
                if let Ok(db) = SqliteReadOnly::open(&db_path) {
                    if let Ok(rows) = db.query_rows(
                        "SELECT host_key, name, path, value, encrypted_value, expires_utc, is_secure, is_httponly FROM cookies LIMIT 1500",
                    ) {
                        let key_slice = aes_key.as_ref().map(|k| k.as_slice());
                        let now = crate::state::unix_now();
                        for r in rows {
                            let host = r.first().and_then(|v| v.as_str()).unwrap_or("").trim();
                            let name = r.get(1).and_then(|v| v.as_str()).unwrap_or("").trim();
                            let path = r.get(2).and_then(|v| v.as_str()).unwrap_or("/");
                            let exp = r.get(5).and_then(|v| v.as_i64()).map(webkit_us_to_unix_secs).unwrap_or(0);
                            if host.is_empty() || name.is_empty() || (exp > 0 && exp < now) {
                                continue;
                            }
                            let plain_val = r.get(3).and_then(|v| v.as_str()).unwrap_or("");
                            let val_str = if !plain_val.is_empty() {
                                Some(plain_val.to_string())
                            } else if let Some(blob) = r.get(4).and_then(|v| v.as_blob()) {
                                match decrypt_chromium_blob(blob, key_slice) {
                                    ChromiumSecret::Plain(p) => Some(p.to_string()),
                                    _ => None,
                                }
                            } else {
                                None
                            };
                            if let Some(value) = val_str {
                                out.cookies.push(ImportedCookie {
                                    host: host.to_string(),
                                    name: name.to_string(),
                                    value,
                                    path: path.to_string(),
                                    expires_utc: exp,
                                    is_secure: r.get(6).and_then(|v| v.as_i64()).unwrap_or(0) != 0,
                                    is_http_only: r.get(7).and_then(|v| v.as_i64()).unwrap_or(0) != 0,
                                });
                            }
                        }
                    }
                }
            }
            Err(SqlCopyErr::Locked) => out.locked_files.push("Cookies".to_string()),
            _ => {}
        }
    }
}

// --- Chromium SNSS Session Tab Parser (Zero-Dependency) ---

fn extract_chromium_session_tabs(profile_dir: &Path) -> Vec<ImportedTab> {
    let mut candidate_files: Vec<PathBuf> = Vec::new();
    let sessions_dir = profile_dir.join("Sessions");
    if let Ok(entries) = fs::read_dir(&sessions_dir) {
        let mut sess: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_file()
                    && p.file_name()
                        .and_then(|n| n.to_str())
                        .map(|n| n.starts_with("Session_") || n.starts_with("Tabs_"))
                        .unwrap_or(false)
            })
            .collect();
        sess.sort_by_key(|p| {
            std::cmp::Reverse(p.metadata().and_then(|m| m.modified()).ok())
        });
        candidate_files.extend(sess.into_iter().take(2));
    }
    for legacy in ["Current Session", "Current Tabs", "Last Session", "Last Tabs"] {
        let p = profile_dir.join(legacy);
        if p.is_file() {
            candidate_files.push(p);
        }
    }

    let mut seen = HashSet::new();
    let mut tabs = Vec::new();
    for path in candidate_files {
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        let parsed = parse_snss_tabs(&bytes);
        for t in parsed {
            if seen.insert(t.url.clone()) {
                tabs.push(t);
            }
        }
        if !tabs.is_empty() {
            break;
        }
    }
    tabs.truncate(40);
    tabs
}

fn read_i32_le(buf: &[u8], off: usize) -> Option<i32> {
    let bytes: [u8; 4] = buf.get(off..off + 4)?.try_into().ok()?;
    Some(i32::from_le_bytes(bytes))
}

fn read_pickle_string(buf: &[u8], off: &mut usize) -> Option<String> {
    if *off + 4 > buf.len() {
        return None;
    }
    let len = u32::from_le_bytes(buf[*off..*off + 4].try_into().ok()?) as usize;
    *off += 4;
    if len > 4096 || *off + len > buf.len() {
        return None;
    }
    let s = String::from_utf8_lossy(&buf[*off..*off + len]).into_owned();
    *off += (len + 3) & !3; // 4-byte pickle alignment
    Some(s)
}

fn read_pickle_string16(buf: &[u8], off: &mut usize) -> Option<String> {
    if *off + 4 > buf.len() {
        return None;
    }
    let char_len = u32::from_le_bytes(buf[*off..*off + 4].try_into().ok()?) as usize;
    *off += 4;
    let byte_len = char_len.checked_mul(2)?;
    if byte_len > 4096 || *off + byte_len > buf.len() {
        return None;
    }
    let u16s: Vec<u16> = buf[*off..*off + byte_len]
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    *off += (byte_len + 3) & !3;
    Some(String::from_utf16_lossy(&u16s))
}

fn parse_snss_tabs(bytes: &[u8]) -> Vec<ImportedTab> {
    if bytes.len() < 8 || &bytes[..4] != b"SNSS" {
        return Vec::new();
    }
    let mut tab_navs: HashMap<i32, (String, String)> = HashMap::new();
    let mut tab_order: Vec<i32> = Vec::new();
    let mut pinned_tabs: HashSet<i32> = HashSet::new();
    let mut closed_tabs: HashSet<i32> = HashSet::new();

    let mut pos = 8usize;
    while pos + 3 <= bytes.len() {
        let cmd_size = u16::from_le_bytes([bytes[pos], bytes[pos + 1]]) as usize;
        pos += 2;
        if cmd_size == 0 || pos + cmd_size > bytes.len() {
            break;
        }
        let cmd_id = bytes[pos];
        let payload = &bytes[pos + 1..pos + cmd_size];
        pos += cmd_size;

        // Command 1 (TabRestore) / Command 6 (Session): UpdateTabNavigation (Pickle)
        if (cmd_id == 1 || cmd_id == 6) && payload.len() >= 16 {
            // Pickle payload starts with 4-byte payload_size, then tab_id (i32), index (i32), url (String), title (String16)
            let mut off = 4usize;
            if off + 8 <= payload.len() {
                let Some(tab_id) = read_i32_le(payload, off) else { continue; };
                off += 8; // skip tab_id + nav_index
                if let Some(url) = read_pickle_string(payload, &mut off) {
                    if url.starts_with("http://") || url.starts_with("https://") {
                        let title = read_pickle_string16(payload, &mut off).unwrap_or_default();
                        if !tab_navs.contains_key(&tab_id) {
                            tab_order.push(tab_id);
                        }
                        tab_navs.insert(tab_id, (url, title));
                        closed_tabs.remove(&tab_id);
                    }
                }
            }
        } else if cmd_id == 12 && payload.len() >= 5 {
            // kCommandSetPinnedState: tab_id (i32) + pinned (u8)
            let Some(tab_id) = read_i32_le(payload, 0) else { continue; };
            if payload[4] != 0 {
                pinned_tabs.insert(tab_id);
            } else {
                pinned_tabs.remove(&tab_id);
            }
        } else if cmd_id == 16 && payload.len() >= 4 {
            // kCommandTabClosed: tab_id (i32)
            let Some(tab_id) = read_i32_le(payload, 0) else { continue; };
            closed_tabs.insert(tab_id);
        }
    }

    let mut out = Vec::new();
    for tid in tab_order {
        if closed_tabs.contains(&tid) {
            continue;
        }
        if let Some((url, title)) = tab_navs.remove(&tid) {
            out.push(ImportedTab {
                title: if title.trim().is_empty() { url.clone() } else { title.trim().to_string() },
                url,
                pinned: pinned_tabs.contains(&tid),
            });
        }
    }
    out
}

// --- Firefox Direct Reader ---

fn extract_firefox(
    src: &DetectedBrowserSource,
    opts: &ImportOptions,
    primary_password: Option<&str>,
    tmp: &mut TempImportDir,
    out: &mut ExtractedBrowserData,
    on_step: &dyn Fn(&str),
) {
    // 1. Bookmarks & 2. History (places.sqlite + jsonlz4 fallback)
    if opts.bookmarks || opts.history {
        on_step("Bookmarks & History");
        let places_copy = tmp.copy_sqlite(&src.profile_dir.join("places.sqlite"), "ff_places", false);
        match places_copy {
            Ok(db_path) => {
                if let Ok(db) = SqliteReadOnly::open(&db_path) {
                    if opts.bookmarks {
                        let mut folders: HashMap<i64, (String, i64)> = HashMap::new();
                        if let Ok(frows) = db.query_rows(
                            "SELECT id, title, parent FROM moz_bookmarks WHERE type = 2",
                        ) {
                            for r in frows {
                                let id = r.first().and_then(|v| v.as_i64()).unwrap_or(0);
                                let title = r.get(1).and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                                let parent = r.get(2).and_then(|v| v.as_i64()).unwrap_or(0);
                                folders.insert(id, (title, parent));
                            }
                        }
                        if let Ok(brows) = db.query_rows(
                            "SELECT b.title, p.url, b.parent FROM moz_bookmarks b JOIN moz_places p ON b.fk = p.id WHERE b.type = 1",
                        ) {
                            for r in brows {
                                let url = r.get(1).and_then(|v| v.as_str()).unwrap_or("").trim();
                                if !(url.starts_with("http://") || url.starts_with("https://")) {
                                    continue;
                                }
                                let title = r.first().and_then(|v| v.as_str()).unwrap_or("").trim();
                                let parent = r.get(2).and_then(|v| v.as_i64()).unwrap_or(0);
                                let folder = resolve_firefox_folder(&folders, parent, &src.browser_name);
                                out.bookmarks.push(ImportedBookmark {
                                    title: if title.is_empty() { url.to_string() } else { title.to_string() },
                                    url: url.to_string(),
                                    folder,
                                });
                            }
                        }
                    }
                    if opts.history {
                        if let Ok(hrows) = db.query_rows(
                            "SELECT url, title, last_visit_date FROM moz_places WHERE visit_count > 0 AND last_visit_date IS NOT NULL ORDER BY last_visit_date DESC LIMIT 2000",
                        ) {
                            for r in hrows {
                                let url = r.first().and_then(|v| v.as_str()).unwrap_or("").trim();
                                if !(url.starts_with("http://") || url.starts_with("https://")) {
                                    continue;
                                }
                                let title = r.get(1).and_then(|v| v.as_str()).unwrap_or("").trim();
                                let ts = r.get(2).and_then(|v| v.as_i64()).unwrap_or(0) / 1_000_000;
                                out.history.push(ImportedHistory {
                                    title: if title.is_empty() { url.to_string() } else { title.to_string() },
                                    url: url.to_string(),
                                    visited_at: ts.max(0),
                                });
                            }
                        }
                    }
                }
            }
            Err(SqlCopyErr::Locked) => out.locked_files.push("places.sqlite".to_string()),
            _ => {}
        }
        // Fallback to newest jsonlz4 backup if bookmarks still empty
        if opts.bookmarks && out.bookmarks.is_empty() {
            if let Some(backup) = newest_firefox_bookmark_backup(&src.profile_dir) {
                if let Ok(bytes) = fs::read(&backup) {
                    let json_str = if bytes.starts_with(b"mozLz40\0") && bytes.len() >= 12 {
                        let exp = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
                        decompress_lz4_block(&bytes[12..], exp)
                            .ok()
                            .and_then(|d| String::from_utf8(d).ok())
                    } else {
                        String::from_utf8(bytes).ok()
                    };
                    if let Some(txt) = json_str {
                        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&txt) {
                            collect_firefox_node_with_folder(&val, &src.browser_name, &mut out.bookmarks);
                        }
                    }
                }
            }
        }
    }

    // 3. Passwords (key4.db + logins.json)
    if opts.passwords {
        on_step("Passwords");
        let logins_path = src.profile_dir.join("logins.json");
        if logins_path.is_file() {
            match tmp.copy_sqlite(&src.profile_dir.join("key4.db"), "ff_key4", true) {
                Ok(key4_path) => {
                    extract_firefox_passwords(
                        &key4_path,
                        &logins_path,
                        &src.browser_name,
                        primary_password.unwrap_or(""),
                        out,
                    );
                }
                Err(SqlCopyErr::Locked) => out.locked_files.push("key4.db".to_string()),
                _ => {}
            }
        }
    }

    // 4. Open / Pinned Tabs (recovery.jsonlz4)
    if opts.tabs {
        on_step("Open Tabs");
        let candidates = [
            src.profile_dir.join("sessionstore-backups").join("recovery.jsonlz4"),
            src.profile_dir.join("sessionstore-backups").join("previous.jsonlz4"),
            src.profile_dir.join("sessionstore.jsonlz4"),
        ];
        for cand in candidates {
            if let Ok(bytes) = fs::read(&cand) {
                if bytes.starts_with(b"mozLz40\0") && bytes.len() >= 12 {
                    let exp = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
                    if exp <= 32 * 1024 * 1024 {
                        if let Ok(decompressed) = decompress_lz4_block(&bytes[12..], exp) {
                            if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&decompressed) {
                                if let Some(wins) = val.get("windows").and_then(|w| w.as_array()) {
                                    for win in wins {
                                        if let Some(tabs) = win.get("tabs").and_then(|t| t.as_array()) {
                                            for tab in tabs {
                                                let pinned = tab.get("pinned").and_then(|p| p.as_bool()).unwrap_or(false);
                                                let idx = tab.get("index").and_then(|i| i.as_u64()).unwrap_or(1) as usize;
                                                if let Some(entries) = tab.get("entries").and_then(|e| e.as_array()) {
                                                    if let Some(cur) = entries.get(idx.saturating_sub(1)).or_else(|| entries.last()) {
                                                        let url = cur.get("url").and_then(|u| u.as_str()).unwrap_or("");
                                                        if url.starts_with("http://") || url.starts_with("https://") {
                                                            let title = cur.get("title").and_then(|t| t.as_str()).unwrap_or(url);
                                                            out.tabs.push(ImportedTab {
                                                                url: url.to_string(),
                                                                title: title.to_string(),
                                                                pinned,
                                                            });
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                                break;
                            }
                        }
                    }
                }
            }
        }
    }

    // 5. Autofill (formhistory.sqlite)
    if opts.autofill {
        on_step("Autofill");
        match tmp.copy_sqlite(&src.profile_dir.join("formhistory.sqlite"), "ff_formhist", false) {
            Ok(db_path) => {
                if let Ok(db) = SqliteReadOnly::open(&db_path) {
                    if let Ok(rows) = db.query_rows(
                        "SELECT fieldname, value FROM moz_formhistory ORDER BY timesUsed DESC LIMIT 300",
                    ) {
                        for r in rows {
                            let name = r.first().and_then(|v| v.as_str()).unwrap_or("").trim();
                            let value = r.get(1).and_then(|v| v.as_str()).unwrap_or("").trim();
                            if !name.is_empty() && !value.is_empty() && value.len() <= 256 {
                                out.autofill.push(AutofillEntry {
                                    id: Uuid::new_v4().to_string(),
                                    kind: "field".to_string(),
                                    name: name.to_string(),
                                    value: value.to_string(),
                                    label: src.browser_name.clone(),
                                });
                            }
                        }
                    }
                }
            }
            Err(SqlCopyErr::Locked) => out.locked_files.push("formhistory.sqlite".to_string()),
            _ => {}
        }
    }

    // 6. Search Engines (search.json.mozlz4)
    if opts.search_engines {
        on_step("Search Engines");
        let sp = src.profile_dir.join("search.json.mozlz4");
        if let Ok(bytes) = fs::read(&sp) {
            if bytes.starts_with(b"mozLz40\0") && bytes.len() >= 12 {
                let exp = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
                if exp <= 16 * 1024 * 1024 {
                    if let Ok(dec) = decompress_lz4_block(&bytes[12..], exp) {
                        if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&dec) {
                            if let Some(engines) = val.get("engines").and_then(|e| e.as_array()) {
                                for eng in engines {
                                    let name = eng.get("_name").and_then(|n| n.as_str()).unwrap_or("").trim();
                                    let kw = eng.get("_definedAliases").and_then(|a| a.as_array()).and_then(|a| a.first()).and_then(|s| s.as_str()).unwrap_or("");
                                    let url = eng.get("_urls").and_then(|u| u.as_array()).and_then(|u| u.first()).and_then(|o| o.get("template")).and_then(|t| t.as_str()).unwrap_or("");
                                    if !name.is_empty() && (url.starts_with("http://") || url.starts_with("https://")) {
                                        out.search_engines.push(ImportedSearchEngine {
                                            name: name.to_string(),
                                            keyword: kw.to_string(),
                                            url: url.replace("{searchTerms}", "%s"),
                                        });
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // 7. Cookies (cookies.sqlite, optional)
    if opts.cookies {
        on_step("Cookies");
        match tmp.copy_sqlite(&src.profile_dir.join("cookies.sqlite"), "ff_cookies", true) {
            Ok(db_path) => {
                if let Ok(db) = SqliteReadOnly::open(&db_path) {
                    if let Ok(rows) = db.query_rows(
                        "SELECT host, name, value, path, expiry, isSecure, isHttpOnly FROM moz_cookies LIMIT 1500",
                    ) {
                        let now = crate::state::unix_now();
                        for r in rows {
                            let host = r.first().and_then(|v| v.as_str()).unwrap_or("").trim();
                            let name = r.get(1).and_then(|v| v.as_str()).unwrap_or("").trim();
                            let val = r.get(2).and_then(|v| v.as_str()).unwrap_or("");
                            let path = r.get(3).and_then(|v| v.as_str()).unwrap_or("/");
                            let exp = r.get(4).and_then(|v| v.as_i64()).unwrap_or(0);
                            if host.is_empty() || name.is_empty() || (exp > 0 && exp < now) {
                                continue;
                            }
                            out.cookies.push(ImportedCookie {
                                host: host.to_string(),
                                name: name.to_string(),
                                value: val.to_string(),
                                path: path.to_string(),
                                expires_utc: exp,
                                is_secure: r.get(5).and_then(|v| v.as_i64()).unwrap_or(0) != 0,
                                is_http_only: r.get(6).and_then(|v| v.as_i64()).unwrap_or(0) != 0,
                            });
                        }
                    }
                }
            }
            Err(SqlCopyErr::Locked) => out.locked_files.push("cookies.sqlite".to_string()),
            _ => {}
        }
    }
}

fn extract_firefox_passwords(
    key4_path: &Path,
    logins_path: &Path,
    browser_name: &str,
    primary_password: &str,
    out: &mut ExtractedBrowserData,
) {
    let Ok(db) = SqliteReadOnly::open(key4_path) else {
        return;
    };
    let Ok(meta_rows) = db.query_rows("SELECT item1, item2 FROM metadata WHERE id = 'password'") else {
        return;
    };
    let Some(mrow) = meta_rows.first() else {
        return;
    };
    let (Some(global_salt), Some(item2)) = (
        mrow.first().and_then(|v| v.as_blob()),
        mrow.get(1).and_then(|v| v.as_blob()),
    ) else {
        return;
    };

    // Verify primary password against `password-check` sentinel
    match decrypt_nss_pbe(global_salt, primary_password.as_bytes(), item2) {
        Ok(check) if check.starts_with(b"password-check") => {}
        _ => {
            out.needs_firefox_primary_password = true;
            return;
        }
    }

    let Ok(priv_rows) = db.query_rows("SELECT a11 FROM nssPrivate WHERE a11 IS NOT NULL LIMIT 1") else {
        return;
    };
    let Some(a11) = priv_rows.first().and_then(|r| r.first()).and_then(|v| v.as_blob()) else {
        return;
    };
    let Ok(master_key) = decrypt_nss_pbe(global_salt, primary_password.as_bytes(), a11) else {
        out.needs_firefox_primary_password = true;
        return;
    };
    let master_key = Zeroizing::new(master_key);
    if master_key.len() < 24 {
        return;
    }

    let Ok(raw_logins) = fs::read_to_string(logins_path) else {
        return;
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw_logins) else {
        return;
    };
    let Some(arr) = val.get("logins").and_then(|l| l.as_array()) else {
        return;
    };
    for item in arr {
        let host = item.get("hostname").and_then(|h| h.as_str()).unwrap_or("").trim();
        let enc_u = item.get("encryptedUsername").and_then(|u| u.as_str()).unwrap_or("");
        let enc_p = item.get("encryptedPassword").and_then(|p| p.as_str()).unwrap_or("");
        if host.is_empty() || enc_p.is_empty() {
            continue;
        }
        let ts_ms = item
            .get("timePasswordChanged")
            .and_then(|t| t.as_i64())
            .or_else(|| item.get("timeCreated").and_then(|t| t.as_i64()))
            .unwrap_or(0);
        let username = decrypt_firefox_login_field(&master_key[..24], enc_u).unwrap_or_default();
        if let Ok(password) = decrypt_firefox_login_field(&master_key[..24], enc_p) {
            if !password.is_empty() {
                out.passwords.push(ImportedPassword {
                    origin: normalize_origin_url(host),
                    username,
                    password,
                    notes: format!("Imported from {}", browser_name),
                    totp_secret: String::new(),
                    updated_at: (ts_ms / 1000).max(0),
                });
            }
        }
    }
}

fn resolve_firefox_folder(
    folders: &HashMap<i64, (String, i64)>,
    parent_id: i64,
    browser_root: &str,
) -> String {
    let mut chain = Vec::new();
    let mut cur = parent_id;
    let mut depth = 0;
    while cur > 1 && depth < 12 {
        depth += 1;
        let Some((title, next_parent)) = folders.get(&cur) else {
            break;
        };
        if !title.is_empty() && !matches!(title.as_str(), "menu" | "toolbar" | "unfiled" | "mobile") {
            chain.push(title.as_str());
        }
        if *next_parent == cur {
            break;
        }
        cur = *next_parent;
    }
    chain.reverse();
    if chain.is_empty() {
        browser_root.to_string()
    } else {
        format!("{} / {}", browser_root, chain.join(" / "))
    }
}

fn normalize_origin_url(raw_url: &str) -> String {
    if let Ok(u) = url::Url::parse(raw_url) {
        if u.scheme() == "http" || u.scheme() == "https" {
            return u.origin().ascii_serialization();
        }
    }
    if !raw_url.contains("://") && raw_url.contains('.') {
        format!("https://{}", raw_url)
    } else {
        raw_url.to_string()
    }
}

// --- Bookmark & CSV File Parsers (Kept & Enhanced with Folder Support) ---

pub fn parse_chromium_bookmarks_with_folders(
    raw: &str,
    root_folder: &str,
) -> Result<Vec<ImportedBookmark>, String> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| format!("Invalid JSON: {}", e))?;
    let Some(roots) = val.get("roots").and_then(|r| r.as_object()) else {
        return Err("Missing Chromium roots object".to_string());
    };
    let mut out = Vec::new();
    for (_k, node) in roots {
        collect_chromium_node_with_folder(node, root_folder, &mut out);
    }
    Ok(out)
}

fn collect_chromium_node_with_folder(
    node: &serde_json::Value,
    cur_folder: &str,
    out: &mut Vec<ImportedBookmark>,
) {
    if let Some(url) = node.get("url").and_then(|u| u.as_str()) {
        if url.starts_with("http://") || url.starts_with("https://") {
            let title = node.get("name").and_then(|n| n.as_str()).unwrap_or(url).trim();
            out.push(ImportedBookmark {
                title: if title.is_empty() { url.to_string() } else { title.to_string() },
                url: url.to_string(),
                folder: cur_folder.to_string(),
            });
        }
    }
    if let Some(children) = node.get("children").and_then(|c| c.as_array()) {
        let name = node.get("name").and_then(|n| n.as_str()).unwrap_or("").trim();
        let next_folder = if name.is_empty()
            || matches!(
                name.to_ascii_lowercase().as_str(),
                "bookmarks bar" | "favorites bar" | "other bookmarks" | "other favorites" | "mobile bookmarks"
            ) {
            cur_folder.to_string()
        } else if cur_folder.is_empty() {
            name.to_string()
        } else {
            format!("{} / {}", cur_folder, name)
        };
        for ch in children {
            collect_chromium_node_with_folder(ch, &next_folder, out);
        }
    }
}

fn collect_firefox_node_with_folder(
    node: &serde_json::Value,
    cur_folder: &str,
    out: &mut Vec<ImportedBookmark>,
) {
    if let Some(uri) = node.get("uri").and_then(|u| u.as_str()) {
        if uri.starts_with("http://") || uri.starts_with("https://") {
            let title = node.get("title").and_then(|t| t.as_str()).unwrap_or(uri).trim();
            out.push(ImportedBookmark {
                title: if title.is_empty() { uri.to_string() } else { title.to_string() },
                url: uri.to_string(),
                folder: cur_folder.to_string(),
            });
        }
    }
    if let Some(children) = node.get("children").and_then(|c| c.as_array()) {
        let title = node.get("title").and_then(|t| t.as_str()).unwrap_or("").trim();
        let next_folder = if title.is_empty()
            || matches!(title.to_ascii_lowercase().as_str(), "bookmarks menu" | "bookmarks toolbar" | "other bookmarks" | "mobile bookmarks")
        {
            cur_folder.to_string()
        } else if cur_folder.is_empty() {
            title.to_string()
        } else {
            format!("{} / {}", cur_folder, title)
        };
        for ch in children {
            collect_firefox_node_with_folder(ch, &next_folder, out);
        }
    }
}

pub fn parse_bookmarks_any_file(path: &Path) -> Result<Vec<(String, String)>, String> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext == "jsonlz4" {
        return parse_firefox_bookmarks_file(path);
    }
    if ext == "html" || ext == "htm" {
        let raw = fs::read_to_string(path).map_err(|e| format!("Failed to read file: {}", e))?;
        return Ok(parse_netscape_html_bookmarks(&raw));
    }
    let bytes = fs::read(path).map_err(|e| format!("Failed to read file: {}", e))?;
    if bytes.starts_with(b"mozLz40\0") {
        return parse_firefox_jsonlz4_bytes(&bytes);
    }
    let text = String::from_utf8_lossy(&bytes);
    let trimmed = text.trim_start();
    if trimmed.starts_with('{') {
        if let Ok(items) = parse_chromium_bookmarks_str(&text) {
            if !items.is_empty() {
                return Ok(items);
            }
        }
        if let Ok(items) = parse_firefox_bookmarks_json_str(&text) {
            return Ok(items);
        }
        Err("Unrecognized JSON bookmarks format.".to_string())
    } else {
        let items = parse_netscape_html_bookmarks(&text);
        if items.is_empty() {
            Err("No bookmarks found in file.".to_string())
        } else {
            Ok(items)
        }
    }
}

pub fn parse_chromium_bookmarks_file(path: &Path) -> Result<Vec<(String, String)>, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("Read error: {}", e))?;
    parse_chromium_bookmarks_str(&raw)
}

pub fn parse_chromium_bookmarks_str(raw: &str) -> Result<Vec<(String, String)>, String> {
    Ok(parse_chromium_bookmarks_with_folders(raw, "")?
        .into_iter()
        .map(|b| (b.title, b.url))
        .collect())
}

pub fn parse_firefox_bookmarks_file(path: &Path) -> Result<Vec<(String, String)>, String> {
    let bytes = fs::read(path).map_err(|e| format!("Read error: {}", e))?;
    if bytes.starts_with(b"mozLz40\0") {
        parse_firefox_jsonlz4_bytes(&bytes)
    } else {
        let text = String::from_utf8(bytes).map_err(|_| "Invalid UTF-8".to_string())?;
        parse_firefox_bookmarks_json_str(&text)
    }
}

fn parse_firefox_jsonlz4_bytes(bytes: &[u8]) -> Result<Vec<(String, String)>, String> {
    if bytes.len() < 12 || !bytes.starts_with(b"mozLz40\0") {
        return Err("Invalid mozLz40 header".to_string());
    }
    let expected_len = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
    if expected_len > 32 * 1024 * 1024 {
        return Err("Bookmark backup too large".to_string());
    }
    let decompressed = decompress_lz4_block(&bytes[12..], expected_len)?;
    let text = String::from_utf8(decompressed).map_err(|_| "Invalid UTF-8 in backup".to_string())?;
    parse_firefox_bookmarks_json_str(&text)
}

pub fn parse_firefox_bookmarks_json_str(raw: &str) -> Result<Vec<(String, String)>, String> {
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| format!("Invalid JSON: {}", e))?;
    let mut out = Vec::new();
    collect_firefox_node_with_folder(&val, "", &mut out);
    Ok(out.into_iter().map(|b| (b.title, b.url)).collect())
}

fn decompress_lz4_block(src: &[u8], expected_len: usize) -> Result<Vec<u8>, String> {
    let mut dst = Vec::with_capacity(expected_len);
    let mut i = 0usize;
    while i < src.len() {
        let token = src[i] as usize;
        i += 1;

        let mut lit_len = token >> 4;
        if lit_len == 15 {
            loop {
                if i >= src.len() {
                    return Err("Truncated LZ4 literal length".to_string());
                }
                let b = src[i] as usize;
                i += 1;
                lit_len += b;
                if b != 255 {
                    break;
                }
            }
        }
        if i + lit_len > src.len() {
            return Err("Truncated LZ4 literal bytes".to_string());
        }
        dst.extend_from_slice(&src[i..i + lit_len]);
        i += lit_len;

        if i >= src.len() {
            break;
        }
        if i + 2 > src.len() {
            return Err("Truncated LZ4 match offset".to_string());
        }
        let offset = u16::from_le_bytes([src[i], src[i + 1]]) as usize;
        i += 2;
        if offset == 0 || offset > dst.len() {
            return Err("Invalid LZ4 match offset".to_string());
        }

        let mut match_len = (token & 0x0f) + 4;
        if (token & 0x0f) == 15 {
            loop {
                if i >= src.len() {
                    return Err("Truncated LZ4 match length".to_string());
                }
                let b = src[i] as usize;
                i += 1;
                match_len += b;
                if b != 255 {
                    break;
                }
            }
        }
        for _ in 0..match_len {
            let b = dst[dst.len() - offset];
            dst.push(b);
        }
    }
    Ok(dst)
}

/// Netscape bookmark HTML (exported by every browser) with folder paths ("A / B").
pub fn parse_netscape_html_bookmarks_with_folders(html: &str) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    let lower = html.to_ascii_lowercase();
    let mut stack: Vec<String> = Vec::new();
    let mut pending_folder: Option<String> = None;
    let mut pos = 0usize;
    loop {
        let next_a = lower[pos..].find("<a ").map(|i| (pos + i, 0u8));
        let next_h3 = lower[pos..].find("<h3").map(|i| (pos + i, 1u8));
        let next_dl = lower[pos..].find("<dl").map(|i| (pos + i, 2u8));
        let next_edl = lower[pos..].find("</dl").map(|i| (pos + i, 3u8));
        let Some((at, kind)) = [next_a, next_h3, next_dl, next_edl].into_iter().flatten().min_by_key(|x| x.0) else {
            break;
        };
        let Some(tag_end_rel) = lower[at..].find('>') else { break };
        let tag_end = at + tag_end_rel;
        match kind {
            0 => {
                let tag_slice = &html[at..tag_end];
                let tag_lower = &lower[at..tag_end];
                if let Some(href_idx) = tag_lower.find("href=") {
                    let rest = &tag_slice[href_idx + 5..];
                    let url = if let Some(st) = rest.strip_prefix('"') {
                        st.split('"').next().unwrap_or("")
                    } else if let Some(st) = rest.strip_prefix('\'') {
                        st.split('\'').next().unwrap_or("")
                    } else {
                        rest.split_whitespace().next().unwrap_or("")
                    };
                    let decoded_url = decode_html_entities(url.trim());
                    if decoded_url.starts_with("http://") || decoded_url.starts_with("https://") {
                        let text_start = tag_end + 1;
                        let title = lower[text_start..]
                            .find("</a>")
                            .map(|c| decode_html_entities(html[text_start..text_start + c].trim()))
                            .unwrap_or_default();
                        out.push((
                            if title.is_empty() { decoded_url.clone() } else { title },
                            decoded_url,
                            stack.join(" / "),
                        ));
                    }
                }
            }
            1 => {
                let text_start = tag_end + 1;
                let name = lower[text_start..]
                    .find("</h3>")
                    .map(|c| decode_html_entities(html[text_start..text_start + c].trim()))
                    .unwrap_or_default();
                let tag_lower = &lower[at..tag_end];
                // The browser's own toolbar folder maps to the top level.
                let is_toolbar = tag_lower.contains("personal_toolbar_folder")
                    || matches!(name.to_ascii_lowercase().as_str(), "bookmarks bar" | "favorites bar" | "bookmarks toolbar");
                pending_folder = Some(if is_toolbar { String::new() } else { name });
            }
            2 => {
                if let Some(f) = pending_folder.take() {
                    stack.push(f);
                } else if pos > 0 && !stack.is_empty() {
                    // nested <DL> without a heading: keep the current folder
                    stack.push(String::new());
                }
            }
            _ => {
                stack.pop();
            }
        }
        pos = (tag_end + 1).min(html.len());
    }
    for item in out.iter_mut() {
        item.2 = item
            .2
            .split(" / ")
            .filter(|p| !p.trim().is_empty())
            .collect::<Vec<_>>()
            .join(" / ");
    }
    out
}

/// Bookmarks from any supported file, keeping folders where the format has them.
pub fn parse_bookmarks_file_with_folders(path: &Path) -> Result<Vec<(String, String, String)>, String> {
    let meta = fs::metadata(path).map_err(|e| format!("Failed to read file: {}", e))?;
    if meta.len() > crate::audit_hardening::MAX_BOOKMARKS_IMPORT_BYTES {
        return Err("Bookmarks file is too large (max 25 MB).".to_string());
    }
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
    if ext == "html" || ext == "htm" {
        let raw = fs::read_to_string(path).map_err(|e| format!("Failed to read file: {}", e))?;
        return Ok(parse_netscape_html_bookmarks_with_folders(&raw).into_iter().take(crate::audit_hardening::MAX_BOOKMARKS_IMPORT_COUNT).collect());
    }
    if ext == "json" {
        let raw = fs::read_to_string(path).map_err(|e| format!("Failed to read file: {}", e))?;
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(arr) = val.get("moonbrowser_bookmarks").and_then(|v| v.as_array()) {
                let mut out = Vec::new();
                for b in arr {
                    let url = b.get("url").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                    if !(url.starts_with("http://") || url.starts_with("https://")) {
                        continue;
                    }
                    let title = b.get("title").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                    let folder = b.get("folder").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                    out.push((if title.is_empty() { url.clone() } else { title }, url, folder));
                }
                return Ok(out.into_iter().take(crate::audit_hardening::MAX_BOOKMARKS_IMPORT_COUNT).collect());
            }
            if val.get("roots").is_some() {
                return parse_chromium_bookmarks_with_folders(&raw, "")
                    .map(|v| v.into_iter().map(|b| (b.title, b.url, b.folder)).collect());
            }
        }
    }
    parse_bookmarks_any_file(path).map(|v| v.into_iter().map(|(t, u)| (t, u, String::new())).collect())
}

fn html_escape_attr(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Netscape bookmark HTML in the standard format other browsers can import.
pub fn export_netscape_html(items: &[(String, String, String)]) -> String {
    use std::collections::BTreeMap;
    #[derive(Default)]
    struct Node {
        children: BTreeMap<String, Node>,
        links: Vec<(String, String)>,
    }
    let mut root = Node::default();
    for (title, url, folder) in items {
        let mut cur = &mut root;
        for part in folder.split(" / ").map(|p| p.trim()).filter(|p| !p.is_empty()) {
            cur = cur.children.entry(part.to_string()).or_default();
        }
        cur.links.push((title.clone(), url.clone()));
    }
    fn write(node: &Node, depth: usize, out: &mut String) {
        let pad = "    ".repeat(depth);
        for (name, child) in &node.children {
            out.push_str(&format!("{pad}<DT><H3>{}</H3>\n{pad}<DL><p>\n", html_escape_attr(name)));
            write(child, depth + 1, out);
            out.push_str(&format!("{pad}</DL><p>\n"));
        }
        for (title, url) in &node.links {
            out.push_str(&format!("{pad}<DT><A HREF=\"{}\">{}</A>\n", html_escape_attr(url), html_escape_attr(title)));
        }
    }
    let mut out = String::from("<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n<TITLE>Bookmarks</TITLE>\n<H1>Bookmarks</H1>\n<DL><p>\n");
    write(&root, 1, &mut out);
    out.push_str("</DL><p>\n");
    out
}

pub fn parse_netscape_html_bookmarks(html: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let lower = html.to_ascii_lowercase();
    let bytes = html.as_bytes();
    let mut pos = 0usize;

    while let Some(rel) = lower[pos..].find("<a ") {
        let tag_start = pos + rel;
        let Some(tag_end_rel) = lower[tag_start..].find('>') else {
            break;
        };
        let tag_end = tag_start + tag_end_rel;
        let tag_slice = &html[tag_start..tag_end];
        let tag_lower = &lower[tag_start..tag_end];

        if let Some(href_idx) = tag_lower.find("href=") {
            let val_start = href_idx + 5;
            let rest = &tag_slice[val_start..];
            let url = if let Some(stripped) = rest.strip_prefix('"') {
                stripped.split('"').next().unwrap_or("")
            } else if let Some(stripped) = rest.strip_prefix('\'') {
                stripped.split('\'').next().unwrap_or("")
            } else {
                rest.split_whitespace().next().unwrap_or("")
            };
            let decoded_url = decode_html_entities(url.trim());
            if decoded_url.starts_with("http://") || decoded_url.starts_with("https://") {
                let text_start = tag_end + 1;
                let title = if let Some(close_rel) = lower[text_start..].find("</a>") {
                    decode_html_entities(html[text_start..text_start + close_rel].trim())
                } else {
                    decoded_url.clone()
                };
                out.push((
                    if title.is_empty() { decoded_url.clone() } else { title },
                    decoded_url,
                ));
            }
        }
        pos = (tag_end + 1).min(bytes.len());
    }
    out
}

fn decode_html_entities(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

pub fn parse_passwords_csv_file(path: &Path) -> Result<Vec<ImportedPassword>, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("Failed to read CSV: {}", e))?;
    parse_passwords_csv_str(&raw)
}

pub fn parse_passwords_csv_str(raw: &str) -> Result<Vec<ImportedPassword>, String> {
    let rows = parse_rfc4180_csv(raw.trim_start_matches('\u{feff}'));
    if rows.len() < 2 {
        return Err("CSV file has no password rows.".to_string());
    }
    let header: Vec<String> = rows[0]
        .iter()
        .map(|h| h.trim().to_ascii_lowercase())
        .collect();

    let url_idx = header.iter().position(|h| {
        matches!(
            h.as_str(),
            "url" | "origin" | "hostname" | "website" | "web site" | "login_uri" | "site"
        )
    });
    let user_idx = header
        .iter()
        .position(|h| matches!(h.as_str(), "username" | "user" | "login" | "login_username" | "email"));
    let pass_idx = header
        .iter()
        .position(|h| matches!(h.as_str(), "password" | "pass" | "login_password"));
    let note_idx = header
        .iter()
        .position(|h| matches!(h.as_str(), "note" | "notes" | "comment" | "comments"));
    let name_idx = header.iter().position(|h| matches!(h.as_str(), "name" | "title"));
    let totp_idx = header.iter().position(|h| {
        matches!(
            h.as_str(),
            "totp" | "otp" | "login_totp" | "2fa" | "totp_secret" | "otpauth" | "authenticator"
        )
    });

    let (Some(ui), Some(pi)) = (url_idx, pass_idx) else {
        return Err(
            "CSV must include 'url' and 'password' columns (standard browser password export)."
                .to_string(),
        );
    };

    let now = crate::state::unix_now();
    let mut out = Vec::new();
    for row in rows.iter().skip(1) {
        let raw_url = row.get(ui).map(|s| s.trim()).unwrap_or("");
        let password = row.get(pi).map(|s| s.as_str()).unwrap_or("");
        if raw_url.is_empty() || password.is_empty() {
            continue;
        }
        let username = user_idx
            .and_then(|idx| row.get(idx))
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        let note_str = note_idx
            .and_then(|idx| row.get(idx))
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        let name_str = name_idx
            .and_then(|idx| row.get(idx))
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        let notes = if !note_str.is_empty() { note_str } else { name_str };
        let totp_secret = totp_idx
            .and_then(|idx| row.get(idx))
            .map(|s| s.trim().to_string())
            .unwrap_or_default();

        out.push(ImportedPassword {
            origin: normalize_origin_url(raw_url),
            username,
            password: password.to_string(),
            notes,
            totp_secret,
            updated_at: now,
        });
    }
    Ok(out)
}

fn parse_rfc4180_csv(input: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = input.chars().peekable();

    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(c);
            }
        } else {
            match c {
                '"' if field.is_empty() => in_quotes = true,
                ',' => row.push(std::mem::take(&mut field)),
                '\r' => {
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    row.push(std::mem::take(&mut field));
                    if row.iter().any(|f| !f.trim().is_empty()) {
                        rows.push(std::mem::take(&mut row));
                    } else {
                        row.clear();
                    }
                }
                '\n' => {
                    row.push(std::mem::take(&mut field));
                    if row.iter().any(|f| !f.trim().is_empty()) {
                        rows.push(std::mem::take(&mut row));
                    } else {
                        row.clear();
                    }
                }
                _ => field.push(c),
            }
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        if row.iter().any(|f| !f.trim().is_empty()) {
            rows.push(row);
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_cdp_cookies_keeps_valid_records_only() {
        let parsed = parse_cdp_cookies(
            r#"{"cookies":[{"name":"sid","value":"abc","domain":".example.com","path":"/","expires":0,"secure":true,"httpOnly":true},{"name":"","value":"x","domain":"bad.example"}]}"#,
        );
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].host, "example.com");
        assert_eq!(parsed[0].name, "sid");
        assert!(parsed[0].is_secure && parsed[0].is_http_only);
        assert!(parse_cdp_cookies("not-json").is_empty());
    }

    #[test]
    fn truncated_session_commands_do_not_panic() {
        assert!(read_i32_le(&[1, 2, 3], 0).is_none());
        assert_eq!(read_i32_le(&[1, 0, 0, 0], 0), Some(1));
        let mut short = b"SNSS".to_vec();
        short.extend_from_slice(&[1, 0, 0, 0]);
        short.extend_from_slice(&[4, 0, 16, 1, 2]); // cmd 16 with a short payload
        assert!(parse_snss_tabs(&short).is_empty());
    }

    #[test]
    fn parses_chromium_json_bookmarks_with_folders() {
        let json = r#"{
            "roots": {
                "bookmark_bar": {
                    "name": "Bookmarks Bar",
                    "children": [
                        { "name": "GitHub", "type": "url", "url": "https://github.com/" },
                        {
                            "name": "Dev",
                            "type": "folder",
                            "children": [
                                { "name": "Rust", "type": "url", "url": "https://www.rust-lang.org/" }
                            ]
                        }
                    ]
                }
            }
        }"#;
        let items = parse_chromium_bookmarks_with_folders(json, "BrowserA").unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].folder, "BrowserA");
        assert_eq!(items[1].folder, "BrowserA / Dev");
    }

    #[test]
    fn netscape_html_round_trip_keeps_folders() {
        let items = vec![
            ("Top".to_string(), "https://top.example/".to_string(), String::new()),
            ("Docs & More".to_string(), "https://a.example/?x=1&y=2".to_string(), "Work / Docs".to_string()),
            ("News".to_string(), "https://news.example/".to_string(), "Reading".to_string()),
        ];
        let html = export_netscape_html(&items);
        let mut back = parse_netscape_html_bookmarks_with_folders(&html);
        back.sort();
        let mut want = items.clone();
        want.sort();
        assert_eq!(back, want);
    }

    #[test]
    fn netscape_toolbar_folder_maps_to_top_level() {
        let html = r#"<DL><p><DT><H3 PERSONAL_TOOLBAR_FOLDER="true">Bookmarks bar</H3><DL><p>
            <DT><A HREF="https://bar.example/">Bar</A>
            <DT><H3>Dev</H3><DL><p><DT><A HREF="https://dev.example/">Dev</A></DL><p>
            </DL><p></DL>"#;
        let items = parse_netscape_html_bookmarks_with_folders(html);
        assert!(items.contains(&("Bar".into(), "https://bar.example/".into(), "".into())));
        assert!(items.contains(&("Dev".into(), "https://dev.example/".into(), "Dev".into())));
    }

    #[test]
    fn parses_netscape_html_bookmarks() {
        let html = r#"<!DOCTYPE NETSCAPE-Bookmark-file-1>
        <DL><p>
          <DT><A HREF="https://example.com/?a=1&amp;b=2">Example &amp; Docs</A>
          <DT><A HREF="javascript:void(0)">Ignore JS</A>
        </DL>"#;
        let items = parse_netscape_html_bookmarks(html);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].0, "Example & Docs");
        assert_eq!(items[0].1, "https://example.com/?a=1&b=2");
        let encoded = parse_netscape_html_bookmarks(
            r#"<A HREF="https://example.com/a&amp;lt;b">A &amp;lt; B</A>"#,
        );
        assert_eq!(encoded[0].0, "A &lt; B");
        assert_eq!(encoded[0].1, "https://example.com/a&lt;b");
    }

    #[test]
    fn parses_passwords_csv() {
        let csv = "name,url,username,password,note\nGitHub,https://github.com/login,birmurat,\"p@ss,word\"\"1\",work\n";
        let list = parse_passwords_csv_str(csv).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].origin, "https://github.com");
        assert_eq!(list[0].username, "birmurat");
        assert_eq!(list[0].password, "p@ss,word\"1");
    }

    #[test]
    fn vault_merge_newest_password_wins_and_dedupes() {
        let dir = std::env::temp_dir().join(format!("moon_vault_merge_test_{}", uuid::Uuid::new_v4()));
        let _ = fs::create_dir_all(&dir);
        let mut vm = crate::vault::VaultManager::with_paths(
            dir.join("vault.moonvault"),
            dir.join("vault_hello.dpapi"),
        );
        vm.create("TestMasterPass#2026!").unwrap();

        let mut batch1 = vec![
            ImportedPassword {
                origin: "https://example.com".to_string(),
                username: "alice".to_string(),
                password: "old-password".to_string(),
                notes: "from browser 1".to_string(),
                totp_secret: String::new(),
                updated_at: 1_700_000_000,
            },
            ImportedPassword {
                origin: "https://example.com".to_string(),
                username: "alice".to_string(),
                password: "newest-password".to_string(),
                notes: "from browser 2".to_string(),
                totp_secret: String::new(),
                updated_at: 1_750_000_000,
            },
        ];
        let (imported1, skipped1) = vm.merge_imported_passwords_batch(&mut batch1).unwrap();
        assert_eq!(imported1, 2); // 1 inserted + 1 updated by newer password
        assert_eq!(skipped1, 0);

        // Verify newest password won and plaintext in batch1 was zeroized
        assert!(batch1.iter().all(|r| r.password.is_empty()));
        let list = vm.list_entries().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].password, "newest-password");

        // Re-importing an older or identical entry must NOT overwrite and must dedupe
        let mut batch2 = vec![
            ImportedPassword {
                origin: "https://example.com".to_string(),
                username: "alice".to_string(),
                password: "older-password".to_string(),
                notes: String::new(),
                totp_secret: String::new(),
                updated_at: 1_710_000_000,
            },
            ImportedPassword {
                origin: "https://example.com".to_string(),
                username: "alice".to_string(),
                password: "newest-password".to_string(),
                notes: String::new(),
                totp_secret: String::new(),
                updated_at: 1_750_000_000,
            },
        ];
        let (imported2, skipped2) = vm.merge_imported_passwords_batch(&mut batch2).unwrap();
        assert_eq!(imported2, 0);
        assert_eq!(skipped2, 2);
        let list2 = vm.list_entries().unwrap();
        assert_eq!(list2.len(), 1);
        assert_eq!(list2[0].password, "newest-password");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn live_detect_and_extract_on_host_read_only() {
        let sources = detect_local_bookmark_sources();
        println!("LIVE_DETECTED_PROFILES={}", sources.len());
        let opts = ImportOptions {
            bookmarks: true,
            history: true,
            passwords: true,
            tabs: true,
            autofill: true,
            search_engines: true,
            cookies: false,
        };
        for s in sources.iter().take(5) {
            let ext = extract_from_source(s, &opts, None, &|_| {}).unwrap();
            println!(
                "  PROFILE: {} ({}) [{}] => bm={} hist={} pw_decrypted={} pw_v20={} tabs={} autofill={} engines={} locked={:?} ff_pw={}",
                s.browser_name,
                s.profile_name,
                s.family,
                ext.bookmarks.len(),
                ext.history.len(),
                ext.passwords.len(),
                ext.v20_locked_passwords,
                ext.tabs.len(),
                ext.autofill.len(),
                ext.search_engines.len(),
                ext.locked_files,
                ext.needs_firefox_primary_password,
            );
        }
    }
}
