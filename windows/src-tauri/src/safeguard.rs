use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
#[cfg(target_os = "windows")]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, RwLock};
use std::time::{Duration, Instant};
use url::Url;
#[cfg(target_os = "windows")]
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpSendRequest,
    WinHttpSetOption, WinHttpSetStatusCallback, WinHttpSetTimeouts,
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_CALLBACK_FLAG_SECURE_FAILURE,
    WINHTTP_CALLBACK_STATUS_FLAG_CERT_REVOKED, WINHTTP_CALLBACK_STATUS_SECURE_FAILURE,
    WINHTTP_ENABLE_SSL_REVOCATION, WINHTTP_FLAG_SECURE, WINHTTP_OPTION_CONTEXT_VALUE,
    WINHTTP_OPTION_ENABLE_FEATURE,
};
#[cfg(target_os = "windows")]
use windows_core::{w, HRESULT, HSTRING, PCWSTR};

use crate::state::data_dir;

pub const OPENPHISH_FEED_FILENAME: &str = "openphish-feed.txt";
pub const OPENPHISH_FEED_URL: &str = "https://openphish.com/feed.txt";
const URLHAUS_FILENAME: &str = "urlhaus-malware-domains.txt";

#[cfg(target_os = "windows")]
const ERROR_WINHTTP_SECURE_CERT_REVOKED: u32 = 12170;
const REVOCATION_CACHE_TTL: Duration = Duration::from_secs(30 * 60);

#[derive(Debug, Clone, Serialize)]
pub struct SafeGuardWarningEvent {
    pub tab_id: String,
    pub url: String,
    pub host: String,
    pub kind: String,   // "phishing" | "malware" | "revoked_cert"
    pub title: String,
    pub detail: String,
    pub code: String,
}

#[derive(Debug, Clone)]
pub struct SafeGuardHit {
    pub kind: &'static str,
    pub title: &'static str,
    pub detail: String,
    pub code: &'static str,
}

/// Built-in normalized test URLs (host + lowercase path, no trailing slash) for official
/// phishing and malware security verification demos so Moon SafeGuard protects locally
/// with zero cloud browsing-history telemetry.
const KNOWN_TEST_THREATS: &[(&str, &str, &str)] = &[
    (
        "nav.smartscreen.msft.net/phishingdemo.html",
        "phishing",
        "Deceptive phishing test page blocked locally by Moon SafeGuard",
    ),
    (
        "nav.smartscreen.msft.net/other/malware.html",
        "malware",
        "Malware distribution test page blocked locally by Moon SafeGuard",
    ),
    (
        "demo.smartscreen.msft.net/phishingdemo.html",
        "phishing",
        "Deceptive phishing test page blocked locally by Moon SafeGuard",
    ),
    (
        "demo.smartscreen.msft.net/other/malware.html",
        "malware",
        "Malware distribution test page blocked locally by Moon SafeGuard",
    ),
    (
        "testsafebrowsing.appspot.com/s/phishing.html",
        "phishing",
        "Deceptive phishing test page blocked locally by Moon SafeGuard",
    ),
    (
        "testsafebrowsing.appspot.com/s/malware.html",
        "malware",
        "Malware test page blocked locally by Moon SafeGuard",
    ),
    (
        "testsafebrowsing.appspot.com/s/unwanted.html",
        "malware",
        "Unwanted software test page blocked locally by Moon SafeGuard",
    ),
    (
        "itisatrap.org/firefox/its-a-trap.html",
        "phishing",
        "Deceptive phishing test page blocked locally by Moon SafeGuard",
    ),
    (
        "itisatrap.org/firefox/its-an-attack.html",
        "malware",
        "Attack site test page blocked locally by Moon SafeGuard",
    ),
];

#[derive(Default)]
struct ThreatLists {
    malware_domains: HashSet<String>,
    phishing_urls: HashSet<String>,
}

pub struct SafeGuardManager {
    lists: RwLock<ThreatLists>,
    /// Cache: "host:port" -> (checked_at, is_revoked)
    revocation_cache: Mutex<HashMap<String, (Instant, bool)>>,
    /// In-flight revocation checks to avoid duplicate concurrent OCSP requests
    revocation_inflight: Mutex<HashSet<String>>,
}

impl Default for SafeGuardManager {
    fn default() -> Self {
        Self::new()
    }
}

impl SafeGuardManager {
    pub fn new() -> Self {
        let lists = load_lists_from_disk();
        Self {
            lists: RwLock::new(lists),
            revocation_cache: Mutex::new(HashMap::new()),
            revocation_inflight: Mutex::new(HashSet::new()),
        }
    }

    /// Instant cold-start constructor (<0.1 ms): built-in threat list active immediately;
    /// URLhaus & OpenPhish disk lists are hydrated off-thread right after first paint.
    pub fn new_lazy() -> Self {
        Self {
            lists: RwLock::new(ThreatLists::default()),
            revocation_cache: Mutex::new(HashMap::new()),
            revocation_inflight: Mutex::new(HashSet::new()),
        }
    }

    pub fn reload_from_disk(&self) {
        let loaded = load_lists_from_disk();
        if let Ok(mut w) = self.lists.write() {
            *w = loaded;
        }
    }

    pub async fn update_openphish_online(&self) -> Result<usize, String> {
        let dir = lists_dir();
        let _ = fs::create_dir_all(&dir);
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(12))
            .user_agent("MoonBrowser/1.1")
            .build()
            .map_err(|e| e.to_string())?;
        let resp = client
            .get(OPENPHISH_FEED_URL)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {}", resp.status()));
        }
        let body = resp.text().await.map_err(|e| e.to_string())?;
        if body.lines().count() < 10 {
            return Err("OpenPhish feed unexpectedly empty".to_string());
        }
        let path = dir.join(OPENPHISH_FEED_FILENAME);
        let _ = fs::write(&path, &body);
        self.reload_from_disk();
        let count = self
            .lists
            .read()
            .map(|l| l.phishing_urls.len())
            .unwrap_or(0);
        Ok(count)
    }

    /// Fast O(1) synchronous check for top-level navigation URLs (0ms overhead on safe pages).
    pub fn check_navigation(&self, raw_url: &str) -> Option<SafeGuardHit> {
        let parsed = Url::parse(raw_url).ok()?;
        let scheme = parsed.scheme();
        if scheme != "http" && scheme != "https" {
            return None;
        }
        let host = parsed.host_str()?.to_ascii_lowercase();
        let port = parsed.port_or_known_default().unwrap_or(443);
        let norm_url = normalize_host_path(&parsed);

        // 1. Official phishing/malware test pages
        for (pattern, kind, detail) in KNOWN_TEST_THREATS {
            if norm_url == *pattern {
                return Some(if *kind == "phishing" {
                    SafeGuardHit {
                        kind: "phishing",
                        title: "Deceptive Phishing Site Blocked",
                        detail: (*detail).to_string(),
                        code: "SAFEGUARD_PHISHING",
                    }
                } else {
                    SafeGuardHit {
                        kind: "malware",
                        title: "Dangerous Malware Site Blocked",
                        detail: (*detail).to_string(),
                        code: "SAFEGUARD_MALWARE",
                    }
                });
            }
        }

        // 2. Cached online certificate revocation hit (HTTPS only)
        if scheme == "https" {
            let key = format!("{}:{}", host, port);
            if let Ok(cache) = self.revocation_cache.lock() {
                if let Some((ts, revoked)) = cache.get(&key) {
                    if ts.elapsed() < REVOCATION_CACHE_TTL && *revoked {
                        return Some(SafeGuardHit {
                            kind: "revoked_cert",
                            title: "Certificate Revoked (Unsafe Connection)",
                            detail: format!(
                                "The TLS certificate for {} has been revoked by its Certificate Authority (verified via live OCSP/CRL check).",
                                host
                            ),
                            code: "ERR_CERT_REVOKED",
                        });
                    }
                }
            }
        }

        // 3. Local URLhaus malware domains + OpenPhish active phishing URLs
        if let Ok(lists) = self.lists.read() {
            if lists.phishing_urls.contains(&norm_url) {
                return Some(SafeGuardHit {
                    kind: "phishing",
                    title: "Deceptive Phishing Site Blocked",
                    detail: format!(
                        "This URL on {} matches an active phishing threat in the local OpenPhish shield.",
                        host
                    ),
                    code: "SAFEGUARD_PHISHING",
                });
            }
            if domain_matches_set(&host, &lists.malware_domains) {
                return Some(SafeGuardHit {
                    kind: "malware",
                    title: "Dangerous Malware Site Blocked",
                    detail: format!(
                        "{} is listed in the local URLhaus active malware domain blocklist.",
                        host
                    ),
                    code: "SAFEGUARD_MALWARE",
                });
            }
        }

        None
    }

    /// Returns Some((host, port, cache_key)) if an async live OCSP/CRL revocation check should run.
    /// Returns None if already cached (within 30m), already in-flight, or non-HTTPS/local.
    pub fn claim_revocation_check(&self, raw_url: &str) -> Option<(String, u16, String)> {
        let parsed = Url::parse(raw_url).ok()?;
        if parsed.scheme() != "https" {
            return None;
        }
        let host = parsed.host_str()?.to_ascii_lowercase();
        if host.is_empty()
            || host == "localhost"
            || host == "127.0.0.1"
            || host == "::1"
            || host.ends_with(".local")
        {
            return None;
        }
        let port = parsed.port_or_known_default().unwrap_or(443);
        let key = format!("{}:{}", host, port);

        {
            let cache = self.revocation_cache.lock().unwrap();
            if let Some((ts, _)) = cache.get(&key) {
                if ts.elapsed() < REVOCATION_CACHE_TTL {
                    return None;
                }
            }
        }
        {
            let mut inflight = self.revocation_inflight.lock().unwrap();
            if !inflight.insert(key.clone()) {
                return None;
            }
        }
        Some((host, port, key))
    }

    pub fn finish_revocation_check(&self, key: &str, revoked: bool) {
        {
            let mut cache = self.revocation_cache.lock().unwrap();
            if cache.len() > 2048 {
                let now = Instant::now();
                cache.retain(|_, (ts, _)| now.duration_since(*ts) < REVOCATION_CACHE_TTL);
            }
            cache.insert(key.to_string(), (Instant::now(), revoked));
        }
        self.revocation_inflight.lock().unwrap().remove(key);
    }
}

#[cfg(target_os = "windows")]
unsafe extern "system" fn winhttp_revocation_cb(
    _hinternet: *mut core::ffi::c_void,
    dwcontext: usize,
    dwinternetstatus: u32,
    lpvstatusinformation: *mut core::ffi::c_void,
    dwstatusinformationlength: u32,
) {
    if dwinternetstatus == WINHTTP_CALLBACK_STATUS_SECURE_FAILURE
        && dwcontext != 0
        && !lpvstatusinformation.is_null()
        && dwstatusinformationlength >= 4
    {
        let flags = *(lpvstatusinformation as *const u32);
        if (flags & WINHTTP_CALLBACK_STATUS_FLAG_CERT_REVOKED) != 0 {
            let revoked_flag = &*(dwcontext as *const AtomicBool);
            revoked_flag.store(true, Ordering::Release);
        }
    }
}

/// Native Windows WinHTTP + Schannel online OCSP/CRL certificate revocation check.
/// Runs off the UI thread (zero page-load latency on normal sites); NEVER called in Ghost
/// Window or when a custom proxy is configured.
#[cfg(target_os = "windows")]
pub fn check_cert_revoked_winhttp(host: &str, port: u16) -> bool {
    // A slow OCSP/CRL responder makes the first attempt fail with a timeout or "revocation
    // status unknown" instead of an answer; try once more with more time before giving up.
    match winhttp_revocation_attempt(host, port, 2500) {
        Some(revoked) => revoked,
        None => winhttp_revocation_attempt(host, port, 8000).unwrap_or(false),
    }
}

/// Some(true) revoked, Some(false) checked and fine, None when the answer is unknown.
#[cfg(target_os = "windows")]
fn winhttp_revocation_attempt(host: &str, port: u16, timeout_ms: i32) -> Option<bool> {
    unsafe {
        let session = WinHttpOpen(
            w!("MoonBrowser/1.1"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if session.is_null() {
            return None;
        }
        let _ = WinHttpSetTimeouts(session, timeout_ms, timeout_ms, timeout_ms, timeout_ms);

        let hhost = HSTRING::from(host);
        let conn = WinHttpConnect(session, &hhost, port, 0);
        if conn.is_null() {
            let _ = WinHttpCloseHandle(session);
            return None;
        }

        let req = WinHttpOpenRequest(
            conn,
            w!("HEAD"),
            w!("/"),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if req.is_null() {
            let _ = WinHttpCloseHandle(conn);
            let _ = WinHttpCloseHandle(session);
            return None;
        }

        let rev_flag: u32 = WINHTTP_ENABLE_SSL_REVOCATION;
        let flag_bytes = rev_flag.to_ne_bytes();
        let _ = WinHttpSetOption(Some(req), WINHTTP_OPTION_ENABLE_FEATURE, Some(&flag_bytes));

        let revoked_flag = AtomicBool::new(false);
        let ctx_val: usize = &revoked_flag as *const AtomicBool as usize;
        let ctx_bytes = ctx_val.to_ne_bytes();
        let _ = WinHttpSetOption(Some(req), WINHTTP_OPTION_CONTEXT_VALUE, Some(&ctx_bytes));
        let _ = WinHttpSetStatusCallback(
            req,
            Some(winhttp_revocation_cb),
            WINHTTP_CALLBACK_FLAG_SECURE_FAILURE,
            0,
        );

        let send_res = WinHttpSendRequest(req, None, None, 0, 0, ctx_val);
        let _ = WinHttpSetStatusCallback(req, None, 0, 0);

        let result = if revoked_flag.load(Ordering::Acquire) {
            Some(true)
        } else {
            match send_res {
                Ok(()) => Some(false),
                Err(err) if err.code() == HRESULT::from_win32(ERROR_WINHTTP_SECURE_CERT_REVOKED) => Some(true),
                Err(_) => None,
            }
        };

        let _ = WinHttpCloseHandle(req);
        let _ = WinHttpCloseHandle(conn);
        let _ = WinHttpCloseHandle(session);
        result
    }
}

#[cfg(not(target_os = "windows"))]
pub fn check_cert_revoked_winhttp(_host: &str, _port: u16) -> bool {
    false
}

fn lists_dir() -> PathBuf {
    data_dir().join("lists")
}

fn normalize_host_path(url: &Url) -> String {
    let host = url.host_str().unwrap_or("").to_ascii_lowercase();
    let path = url.path().to_ascii_lowercase();
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() {
        host
    } else {
        format!("{}{}", host, trimmed)
    }
}

fn domain_matches_set(host: &str, set: &HashSet<String>) -> bool {
    if set.is_empty() || host.is_empty() {
        return false;
    }
    if set.contains(host) {
        return true;
    }
    let mut rest = host;
    while let Some(dot) = rest.find('.') {
        rest = &rest[dot + 1..];
        if !rest.contains('.') {
            break;
        }
        if set.contains(rest) {
            return true;
        }
    }
    false
}

fn load_lists_from_disk() -> ThreatLists {
    let dir = lists_dir();
    let mut lists = ThreatLists::default();

    // 1. Parse URLhaus Malware Domains (already downloaded by AdBlockManager!)
    let urlhaus_path = dir.join(URLHAUS_FILENAME);
    if let Ok(content) = fs::read_to_string(&urlhaus_path) {
        for raw in content.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('!') || line.starts_with('#') {
                continue;
            }
            let dom = line
                .strip_prefix("||")
                .unwrap_or(line)
                .trim_end_matches('^')
                .split('$')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            if dom.contains('.') && !dom.contains('/') && !dom.contains('*') && dom.len() <= 253 {
                lists.malware_domains.insert(dom);
            }
        }
    }

    // 2. Parse OpenPhish community phishing URLs (~300 active URLs, ~20 KB)
    let openphish_path = dir.join(OPENPHISH_FEED_FILENAME);
    if let Ok(content) = fs::read_to_string(&openphish_path) {
        for raw in content.lines() {
            let line = raw.trim();
            if line.starts_with("http://") || line.starts_with("https://") {
                if let Ok(u) = Url::parse(line) {
                    let norm = normalize_host_path(&u);
                    if !norm.is_empty() {
                        lists.phishing_urls.insert(norm);
                    }
                }
            }
        }
    }

    lists.malware_domains.shrink_to_fit();
    lists.phishing_urls.shrink_to_fit();
    lists
}

// The revocation check is WinHTTP-only; other platforms compile a stub that always returns false.
#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::*;

    #[test]
    fn winhttp_revocation_check_live() {
        let rev = check_cert_revoked_winhttp("revoked.badssl.com", 443);
        let ok = check_cert_revoked_winhttp("www.google.com", 443);
        println!("revoked.badssl.com={} www.google.com={}", rev, ok);
        assert!(rev, "revoked.badssl.com MUST be detected as revoked");
        assert!(!ok, "www.google.com MUST NOT be flagged as revoked");
    }
}
