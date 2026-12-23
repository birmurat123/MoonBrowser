//! Privacy-first, direct-origin favicon fetcher and local disk cache.
//!
//! - Never contacts any third-party favicon service or tracker.
//! - Strictly disabled in Ghost Windows (zero network requests).
//! - Enforces SSRF protection (public http/https hosts only, rejects localhost,
//!   private/loopback/link-local/ULA/multicast IPs both lexically and after DNS).
//! - Validates image magic bytes (PNG, ICO, JPEG, WebP, GIF only; rejects SVG/HTML).
//! - Enforces 5 s timeout, 256 KB max response body, 7-day positive cache TTL,
//!   and 1-hour negative cache cooldown.

use base64::Engine as _;
use once_cell::sync::Lazy;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use url::Url;

const MAX_FAVICON_BYTES: usize = 256 * 1024;
const MAX_HTML_SNIFF_BYTES: usize = 128 * 1024;
const FETCH_TIMEOUT_SECS: u64 = 5;
const POSITIVE_TTL_SECS: i64 = 7 * 24 * 3600; // 7 days
const NEGATIVE_TTL_SECS: i64 = 3600; // 1 hour
const MAX_REDIRECTS: usize = 3;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct DiskCacheEntry {
    data_uri: Option<String>,
    fetched_at: i64,
}

/// Incremented by clear_cache(); in-flight fetches skip caching if it changed meanwhile.
static CACHE_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

static MEM_CACHE: Lazy<Mutex<HashMap<String, DiskCacheEntry>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));
static IN_FLIGHT: Lazy<Mutex<HashSet<String>>> = Lazy::new(|| Mutex::new(HashSet::new()));
static FAVICON_CLIENT: Lazy<Option<reqwest::Client>> = Lazy::new(|| {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(FETCH_TIMEOUT_SECS))
        .redirect(reqwest::redirect::Policy::none())
        .pool_max_idle_per_host(1)
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36")
        .build()
        .ok()
});

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn cache_dir() -> PathBuf {
    crate::state::data_dir().join("favicons")
}

/// Removes every cached favicon (memory + disk) so visited hostnames do not remain on disk
/// after the user clears browsing history.
pub fn clear_cache() {
    CACHE_GENERATION.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    if let Ok(mut mem) = MEM_CACHE.lock() {
        mem.clear();
    }
    let dir = cache_dir();
    if dir.is_dir() {
        let _ = std::fs::remove_dir_all(&dir);
    }
}

fn host_cache_key(origin: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(origin.as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(32);
    for b in &digest[..16] {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{:02x}", b);
    }
    hex
}

fn cache_file_path(key: &str) -> PathBuf {
    cache_dir().join(format!("{}.json", key))
}

fn is_entry_fresh(entry: &DiskCacheEntry, now: i64) -> bool {
    let age = now.saturating_sub(entry.fetched_at);
    if entry.data_uri.is_some() {
        age < POSITIVE_TTL_SECS
    } else {
        age < NEGATIVE_TTL_SECS
    }
}

/// Returns true if an IP address is private, loopback, link-local, unspecified,
/// multicast, CGNAT, or otherwise non-public.
pub fn is_non_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_non_public_v4(v4),
        IpAddr::V6(v6) => is_non_public_v6(v6),
    }
}

fn is_non_public_v4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_unspecified()
        || ip.is_multicast()
        || (o[0] == 100 && (o[1] & 0b1100_0000) == 64) // CGNAT 100.64.0.0/10
        || (o[0] == 192 && o[1] == 0 && o[2] == 0) // IETF protocol assignments
        || (o[0] == 198 && (o[1] == 18 || o[1] == 19)) // Benchmarking
        || o[0] >= 240 // Reserved
}

fn is_non_public_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_non_public_v4(v4);
    }
    let segs = ip.segments();
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || (segs[0] & 0xfe00) == 0xfc00 // Unique local fc00::/7
        || (segs[0] & 0xffc0) == 0xfe80 // Link-local fe80::/10
        || (segs[0] == 0x2001 && segs[1] == 0x0db8) // Documentation
}

/// Validates that a URL is a public http/https URL safe from SSRF.
pub fn validate_public_favicon_url(raw: &str) -> Result<Url, String> {
    let parsed = Url::parse(raw.trim()).map_err(|_| "Invalid URL".to_string())?;
    match parsed.scheme() {
        "https" | "http" => {}
        _ => return Err("Only http/https URLs are allowed".to_string()),
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("Credentials in URL are not allowed".to_string());
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| "URL missing host".to_string())?
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if host.is_empty()
        || host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
        || host.ends_with(".lan")
        || host.ends_with(".home.arpa")
    {
        return Err("Local/internal hosts are blocked".to_string());
    }
    if let Ok(ip) = host.trim_matches(|c| c == '[' || c == ']').parse::<IpAddr>() {
        if is_non_public_ip(ip) {
            return Err("Private or non-public IP addresses are blocked".to_string());
        }
    }
    Ok(parsed)
}

/// Normalize a page URL to its scheme+host+optional port origin for favicon caching.
pub fn normalize_origin(raw: &str) -> Option<String> {
    let u = validate_public_favicon_url(raw).ok()?;
    let host = u.host_str()?.to_ascii_lowercase();
    let scheme = if u.scheme() == "http" { "https" } else { u.scheme() };
    match u.port() {
        Some(p) if !((scheme == "https" && p == 443) || (scheme == "http" && p == 80)) => {
            Some(format!("{}://{}:{}", scheme, host, p))
        }
        _ => Some(format!("{}://{}", scheme, host)),
    }
}

/// Strictly validate image magic bytes and return the safe raster MIME type.
/// Rejects SVG, HTML, scripts, empty payloads, and oversized payloads (> 256 KB).
pub fn detect_safe_image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.is_empty() || bytes.len() > MAX_FAVICON_BYTES {
        return None;
    }
    // PNG: 89 50 4E 47 0D 0A 1A 0A
    if bytes.len() >= 8 && bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some("image/png");
    }
    // ICO: 00 00 01 00 (icon) or 00 00 02 00 (cursor) with count >= 1
    if bytes.len() >= 6
        && bytes[0] == 0x00
        && bytes[1] == 0x00
        && (bytes[2] == 0x01 || bytes[2] == 0x02)
        && bytes[3] == 0x00
        && u16::from_le_bytes([bytes[4], bytes[5]]) >= 1
    {
        return Some("image/x-icon");
    }
    // JPEG: FF D8 FF
    if bytes.len() >= 3 && bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    // GIF: GIF87a or GIF89a
    if bytes.len() >= 6 && (bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")) {
        return Some("image/gif");
    }
    // WebP: RIFF....WEBP
    if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    None
}

/// Extract the best <link rel="icon"|"shortcut icon"|"apple-touch-icon"> href from HTML.
pub fn extract_icon_href_from_html(html: &str, base: &Url) -> Option<Url> {
    let lower = html.to_ascii_lowercase();
    let mut pos = 0usize;
    let mut best: Option<(u8, String)> = None;

    while let Some(idx) = lower[pos..].find("<link") {
        let start = pos + idx;
        let rest_lower = &lower[start..];
        let Some(end_rel) = rest_lower.find('>') else {
            break;
        };
        let tag_raw = &html[start..start + end_rel + 1];
        let tag_lower = &rest_lower[..end_rel + 1];
        pos = start + end_rel + 1;

        let rel = extract_attr(tag_raw, tag_lower, "rel").unwrap_or_default();
        let rel_l = rel.to_ascii_lowercase();
        let prio = if rel_l.split_whitespace().any(|t| t == "icon") {
            3
        } else if rel_l.contains("apple-touch-icon") {
            2
        } else if rel_l.contains("shortcut") && rel_l.contains("icon") {
            1
        } else {
            0
        };
        if prio == 0 {
            continue;
        }
        if let Some(href) = extract_attr(tag_raw, tag_lower, "href") {
            let href_t = href.trim();
            if href_t.is_empty()
                || href_t.starts_with("data:")
                || href_t.to_ascii_lowercase().ends_with(".svg")
            {
                continue;
            }
            if best.as_ref().map(|(p, _)| prio > *p).unwrap_or(true) {
                best = Some((prio, href_t.to_string()));
            }
        }
    }

    let (_, href) = best?;
    let resolved = base.join(&href).ok()?;
    validate_public_favicon_url(resolved.as_str()).ok()
}

fn extract_attr(tag_raw: &str, tag_lower: &str, attr: &str) -> Option<String> {
    let needle = format!("{}=", attr);
    let mut search_from = 0usize;
    while let Some(rel_idx) = tag_lower[search_from..].find(&needle) {
        let idx = search_from + rel_idx;
        if idx > 0 {
            let prev = tag_lower.as_bytes()[idx - 1];
            if !prev.is_ascii_whitespace() && prev != b'<' {
                search_from = idx + needle.len();
                continue;
            }
        }
        let val_start = idx + needle.len();
        let bytes = tag_raw.as_bytes();
        if val_start >= bytes.len() {
            return None;
        }
        let quote = bytes[val_start];
        if quote == b'"' || quote == b'\'' {
            let rest = &tag_raw[val_start + 1..];
            if let Some(end) = rest.find(quote as char) {
                return Some(rest[..end].to_string());
            }
            return None;
        } else {
            let rest = &tag_raw[val_start..];
            let end = rest
                .find(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/')
                .unwrap_or(rest.len());
            return Some(rest[..end].to_string());
        }
    }
    None
}

async fn verify_dns_public(url: &Url) -> Result<(), String> {
    let host = url
        .host_str()
        .ok_or_else(|| "Missing host".to_string())?;
    let port = url.port_or_known_default().unwrap_or(443);
    if let Ok(ip) = host.trim_matches(|c| c == '[' || c == ']').parse::<IpAddr>() {
        if is_non_public_ip(ip) {
            return Err("Non-public IP".to_string());
        }
        return Ok(());
    }
    let host_owned = host.to_string();
    let addrs = tokio::time::timeout(
        Duration::from_secs(3),
        tokio::task::spawn_blocking(move || {
            use std::net::ToSocketAddrs;
            (host_owned.as_str(), port)
                .to_socket_addrs()
                .map(|it| it.collect::<Vec<_>>())
        }),
    )
    .await
    .map_err(|_| "DNS timeout".to_string())?
    .map_err(|_| "DNS task failed".to_string())?
    .map_err(|_| "DNS resolution failed".to_string())?;

    let mut any = false;
    for sa in addrs {
        any = true;
        if is_non_public_ip(sa.ip()) {
            return Err("Resolved to non-public IP".to_string());
        }
    }
    if !any {
        return Err("No DNS records".to_string());
    }
    Ok(())
}

async fn fetch_url_capped(
    client: &reqwest::Client,
    start_url: Url,
    max_bytes: usize,
) -> Option<(Url, Vec<u8>)> {
    let mut current = start_url;
    for _ in 0..=MAX_REDIRECTS {
        validate_public_favicon_url(current.as_str()).ok()?;
        verify_dns_public(&current).await.ok()?;
        let mut resp = client
            .get(current.clone())
            .header("Accept", "image/png,image/x-icon,image/webp,image/jpeg,image/gif,*/*;q=0.1")
            .send()
            .await
            .ok()?;
        if resp.status().is_redirection() {
            let loc = resp.headers().get(reqwest::header::LOCATION)?.to_str().ok()?;
            current = current.join(loc).ok()?;
            continue;
        }
        if !resp.status().is_success() {
            return None;
        }
        if let Some(cl) = resp.content_length() {
            if cl as usize > max_bytes {
                return None;
            }
        }
        let mut buf = Vec::new();
        while let Ok(Some(chunk)) = resp.chunk().await {
            if buf.len() + chunk.len() > max_bytes {
                return None;
            }
            buf.extend_from_slice(&chunk);
        }
        return Some((current, buf));
    }
    None
}

fn read_disk_cache(key: &str) -> Option<DiskCacheEntry> {
    let raw = std::fs::read_to_string(cache_file_path(key)).ok()?;
    serde_json::from_str::<DiskCacheEntry>(&raw).ok()
}

fn write_disk_cache(key: &str, entry: &DiskCacheEntry) {
    let dir = cache_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(json) = serde_json::to_string(entry) {
        let _ = std::fs::write(cache_file_path(key), json);
    }
}

/// Fetch (or return cached) real favicon as a safe data:<mime>;base64,... URI.
/// Strictly disabled in Ghost Windows.
pub async fn get_favicon_data_uri(page_url: &str, is_ghost: bool) -> Option<String> {
    if is_ghost {
        return None;
    }
    let origin = normalize_origin(page_url)?;
    let key = host_cache_key(&origin);
    let now = now_secs();

    // 1. In-memory cache
    if let Ok(map) = MEM_CACHE.lock() {
        if let Some(entry) = map.get(&key) {
            if is_entry_fresh(entry, now) {
                return entry.data_uri.clone();
            }
        }
    }

    // 2. Disk cache
    if let Some(entry) = read_disk_cache(&key) {
        if is_entry_fresh(&entry, now) {
            let res = entry.data_uri.clone();
            if let Ok(mut map) = MEM_CACHE.lock() {
                if map.len() > 512 {
                    map.clear();
                }
                map.insert(key, entry);
            }
            return res;
        }
    }

    // 3. In-flight deduplication (don't hammer same host concurrently)
    {
        let busy_existing = {
            let mut inflight = IN_FLIGHT.lock().ok()?;
            !inflight.insert(key.clone())
        };
        if busy_existing {
            // Another request for this origin is running: wait for it and reuse its result
            // instead of reporting "no favicon" (which callers would remember).
            for _ in 0..120 {
                tokio::time::sleep(Duration::from_millis(100)).await;
                let busy = IN_FLIGHT.lock().map(|s| s.contains(&key)).unwrap_or(false);
                if !busy {
                    break;
                }
            }
            if let Ok(map) = MEM_CACHE.lock() {
                if let Some(entry) = map.get(&key) {
                    return entry.data_uri.clone();
                }
            }
            return read_disk_cache(&key).and_then(|e| e.data_uri);
        }
    }

    let generation = CACHE_GENERATION.load(std::sync::atomic::Ordering::SeqCst);
    let result = fetch_origin_favicon(&origin).await;

    let entry = DiskCacheEntry {
        data_uri: result.clone(),
        fetched_at: now_secs(),
    };
    // If history (and the favicon cache) was cleared while this fetch was in flight, do not
    // write the hostname back to disk or memory.
    if CACHE_GENERATION.load(std::sync::atomic::Ordering::SeqCst) == generation {
        write_disk_cache(&key, &entry);
        if let Ok(mut map) = MEM_CACHE.lock() {
            if map.len() > 512 {
                map.clear();
            }
            map.insert(key.clone(), entry);
        }
    }
    // Publish the result before clearing the in-flight marker so waiters see it.
    if let Ok(mut inflight) = IN_FLIGHT.lock() {
        inflight.remove(&key);
    }

    result
}

async fn fetch_origin_favicon(origin: &str) -> Option<String> {
    let client = FAVICON_CLIENT.as_ref()?;

    // Attempt 1: /favicon.ico directly on the origin
    let ico_url = Url::parse(&format!("{}/favicon.ico", origin)).ok()?;
    if let Some((_, bytes)) = fetch_url_capped(&client, ico_url, MAX_FAVICON_BYTES).await {
        if let Some(mime) = detect_safe_image_mime(&bytes) {
            let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
            return Some(format!("data:{};base64,{}", mime, b64));
        }
    }

    // Attempt 2: Sniff <link rel="icon"> / apple-touch-icon from root HTML
    let root_url = Url::parse(&format!("{}/", origin)).ok()?;
    let (final_url, html_bytes) = fetch_url_capped(&client, root_url, MAX_HTML_SNIFF_BYTES).await?;
    let html = String::from_utf8_lossy(&html_bytes);
    let icon_url = extract_icon_href_from_html(&html, &final_url)?;
    let (_, icon_bytes) = fetch_url_capped(&client, icon_url, MAX_FAVICON_BYTES).await?;
    let mime = detect_safe_image_mime(&icon_bytes)?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&icon_bytes);
    Some(format!("data:{};base64,{}", mime, b64))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssrf_blocks_private_and_local_hosts() {
        for bad in [
            "http://localhost/favicon.ico",
            "https://sub.localhost/favicon.ico",
            "https://printer.local/favicon.ico",
            "https://app.internal/favicon.ico",
            "http://127.0.0.1/favicon.ico",
            "http://10.0.0.1/favicon.ico",
            "http://172.16.0.5/favicon.ico",
            "http://192.168.1.1/favicon.ico",
            "http://169.254.169.254/latest/meta-data",
            "http://100.64.0.1/favicon.ico",
            "http://[::1]/favicon.ico",
            "http://[fc00::1]/favicon.ico",
            "http://[fe80::1]/favicon.ico",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "https://user:pass@example.com/favicon.ico",
        ] {
            assert!(
                validate_public_favicon_url(bad).is_err(),
                "expected SSRF rejection for: {}",
                bad
            );
        }
        assert!(validate_public_favicon_url("https://example.com/page").is_ok());
        assert!(validate_public_favicon_url("http://wikipedia.org").is_ok());
    }

    #[test]
    fn magic_bytes_accepts_safe_rasters_and_rejects_svg_html_oversized() {
        assert_eq!(
            detect_safe_image_mime(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00]),
            Some("image/png")
        );
        assert_eq!(
            detect_safe_image_mime(&[0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x10]),
            Some("image/x-icon")
        );
        assert_eq!(
            detect_safe_image_mime(&[0xFF, 0xD8, 0xFF, 0xE0]),
            Some("image/jpeg")
        );
        assert_eq!(detect_safe_image_mime(b"GIF89a\x01\x00"), Some("image/gif"));
        assert_eq!(
            detect_safe_image_mime(b"RIFF\x24\x00\x00\x00WEBP"),
            Some("image/webp")
        );
        // Reject SVG, HTML, empty, and >256KB
        assert_eq!(detect_safe_image_mime(b"<svg xmlns='http://www.w3.org/2000/svg'></svg>"), None);
        assert_eq!(detect_safe_image_mime(b"<!DOCTYPE html><html></html>"), None);
        assert_eq!(detect_safe_image_mime(&[]), None);
        let mut oversized = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
        oversized.resize(MAX_FAVICON_BYTES + 1, 0);
        assert_eq!(detect_safe_image_mime(&oversized), None);
    }

    #[test]
    fn html_icon_extraction_skips_svg_and_resolves_relative() {
        let base = Url::parse("https://example.org/").unwrap();
        let html = r#"
            <html><head>
                <link rel="icon" href="/logo.svg">
                <link rel="apple-touch-icon" href="/static/touch.png">
            </head></html>
        "#;
        let found = extract_icon_href_from_html(html, &base).unwrap();
        assert_eq!(found.as_str(), "https://example.org/static/touch.png");
    }

    #[tokio::test]
    async fn ghost_mode_never_fetches_favicon() {
        assert_eq!(get_favicon_data_uri("https://example.com", true).await, None);
    }
}
