//! Security hardening helpers for settings import, extension manifest paths, and locale resolution.

use crate::state::BrowserSettings;

/// Maximum bookmark import file size (25 MB) to prevent OOM on malformed/oversized files.
pub const MAX_BOOKMARKS_IMPORT_BYTES: u64 = 25 * 1024 * 1024;
/// Maximum number of bookmarks imported from a single file.
pub const MAX_BOOKMARKS_IMPORT_COUNT: usize = 50_000;

/// Returns `true` if `loc` is a safe single path segment for `_locales/<loc>/messages.json`.
pub fn is_safe_locale_segment(loc: &str) -> bool {
    !loc.is_empty()
        && loc.len() <= 20
        && loc
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Absolute user-chosen path with no UNC, NUL, or `..` traversal.
pub fn is_safe_user_abs_path(path: &str) -> bool {
    let t = path.trim();
    if t.is_empty() || t.len() > 4096 || t.contains('\0') || t.starts_with("\\\\") {
        return false;
    }
    if t.contains("..") {
        return false;
    }
    std::path::Path::new(t).is_absolute()
}

/// User-chosen save/export paths from the native file dialog. Rejects empty, UNC, NUL,
/// relative traversal, and unexpected extensions so IPC cannot write arbitrary files.
pub fn is_safe_user_save_path(path: &str, allowed_exts: &[&str]) -> bool {
    let t = path.trim();
    if t.is_empty() || t.len() > 4096 || t.contains('\0') || t.starts_with("\\\\") {
        return false;
    }
    if t.contains("..") {
        return false;
    }
    let p = std::path::Path::new(t);
    if !p.is_absolute() {
        return false;
    }
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    allowed_exts.iter().any(|a| ext == a.to_ascii_lowercase())
}

/// User-chosen import/open paths. Same absolute-path and extension rules as save paths.
pub fn is_safe_user_read_path(path: &str, allowed_exts: &[&str]) -> bool {
    is_safe_user_save_path(path, allowed_exts)
}

/// Returns `true` if `raw` is a safe relative extension page path (for popup/options pages).
pub fn is_safe_extension_page_path(raw: &str) -> bool {
    if raw.chars().any(|c| c.is_control()) {
        return false;
    }
    let p = raw.trim();
    if p.is_empty() || p.len() > 256 {
        return false;
    }
    if p.contains("..")
        || p.contains('\\')
        || p.contains("://")
        || p.starts_with("//")
        || p.chars().any(|c| c.is_control())
    {
        return false;
    }
    let trimmed = p.trim_start_matches('/');
    !trimmed.is_empty() && !trimmed.contains(':')
}

fn is_safe_web_or_internal_url(u: &str) -> bool {
    let t = u.trim();
    t.is_empty()
        || t.starts_with("https://")
        || t.starts_with("http://")
        || crate::state::is_internal_page(t)
}

fn is_safe_web_url(u: &str) -> bool {
    let t = u.trim();
    t.is_empty() || t.starts_with("https://") || t.starts_with("http://")
}

/// Sanitize untrusted `BrowserSettings` deserialized from an imported JSON file.
///
/// Preserves machine-local and security-sensitive fields from `current` (download directory,
/// proxy configuration, online translation consent, update skip state, onboarding) and validates
/// URL/language/range fields.
pub fn sanitize_imported_settings(imported: &mut BrowserSettings, current: &BrowserSettings) {
    // Machine-local & security-critical fields must never be overwritten by an imported JSON file
    imported.skipped_update_version = current.skipped_update_version.clone();
    imported.last_seen_version = current.last_seen_version.clone();
    imported.onboarding_completed = current.onboarding_completed;
    imported.ntp_bg_enabled = current.ntp_bg_enabled;
    imported.download_dir = current.download_dir.clone();
    imported.doh_provider = current.doh_provider.clone();
    imported.custom_dns_url = current.custom_dns_url.clone();
    imported.proxy_mode = current.proxy_mode.clone();
    imported.proxy_scheme = current.proxy_scheme.clone();
    imported.proxy_host = current.proxy_host.clone();
    imported.proxy_port = current.proxy_port;
    imported.proxy_bypass_list = current.proxy_bypass_list.clone();
    imported.translate_online_enabled = current.translate_online_enabled;

    if !is_safe_web_or_internal_url(&imported.homepage) {
        imported.homepage = current.homepage.clone();
    }
    if !is_safe_web_url(&imported.custom_search_url) {
        imported.custom_search_url = current.custom_search_url.clone();
    }
    imported.ui_language = crate::i18n::sanitize_ui_lang(&imported.ui_language);
    imported.translate_target_lang = crate::i18n::sanitize_translate_lang(&imported.translate_target_lang);
    imported.ui_scale = imported.ui_scale.clamp(75, 175);
    imported.ntp_bg_dim = imported.ntp_bg_dim.clamp(0, 100);
}


/// Strict cross-platform download filename sanitizer.
/// Strips directory separators, drive prefixes, control/null/BiDi/RLO spoofing characters,
/// invalid Windows filename characters, leading/trailing whitespace and dots, Windows
/// reserved device names (including spaced stems like "CON .txt"), and caps length at 180
/// characters while preserving the file extension to prevent MAX_PATH truncation attacks.
pub fn sanitize_download_filename_strict(raw: &str) -> String {
    let leaf = raw
        .rsplit(|c| c == '/' || c == '\\')
        .next()
        .unwrap_or("download");
    // Strip Windows drive prefix if present (e.g. "C:evil.exe" -> "evil.exe")
    let leaf = if leaf.len() >= 2
        && leaf.as_bytes()[0].is_ascii_alphabetic()
        && leaf.as_bytes()[1] == b':'
    {
        &leaf[2..]
    } else {
        leaf
    };
    let mut clean = String::with_capacity(leaf.len());
    for ch in leaf.chars() {
        let code = ch as u32;
        if ch.is_control()
            || matches!(
                code,
                0x200E | 0x200F | 0x202A..=0x202E | 0x2066..=0x2069 | 0xFEFF
            )
            || matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
        {
            continue;
        }
        clean.push(ch);
    }
    // Iteratively trim both whitespace and dots so "report . ." cannot leave a trailing space
    let trimmed = clean.trim_matches(|c: char| c.is_whitespace() || c == '.');
    let mut safe = if trimmed.is_empty() || trimmed == ".." {
        "download".to_string()
    } else {
        trimmed.to_string()
    };

    // Cap length at 180 chars while preserving extension (up to 16 chars) to prevent MAX_PATH truncation
    const MAX_LEN: usize = 180;
    if safe.chars().count() > MAX_LEN {
        if let Some(dot) = safe.rfind('.') {
            let ext = &safe[dot..];
            let ext_chars = ext.chars().count();
            if ext_chars > 1 && ext_chars <= 16 {
                let keep = MAX_LEN.saturating_sub(ext_chars);
                let stem: String = safe[..dot].chars().take(keep).collect();
                let stem = stem.trim_end_matches(|c: char| c.is_whitespace() || c == '.');
                safe = if stem.is_empty() {
                    format!("download{}", ext)
                } else {
                    format!("{}{}", stem, ext)
                };
            } else {
                safe = safe.chars().take(MAX_LEN).collect::<String>();
                safe = safe.trim_end_matches(|c: char| c.is_whitespace() || c == '.').to_string();
            }
        } else {
            safe = safe.chars().take(MAX_LEN).collect::<String>();
            safe = safe.trim_end_matches(|c: char| c.is_whitespace() || c == '.').to_string();
        }
        if safe.is_empty() {
            safe = "download".to_string();
        }
    }

    let stem_upper = safe
        .split('.')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_uppercase();
    const RESERVED: &[&str] = &[
        "CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$", "CLOCK$",
        "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9",
        "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if RESERVED.contains(&stem_upper.as_str()) {
        format!("_{}", safe)
    } else {
        safe
    }
}

/// Returns true if an IPv4 address is non-public (loopback, RFC1918, link-local,
/// unspecified, broadcast, multicast, documentation, or CGNAT 100.64.0.0/10).
fn is_non_public_ipv4(ip: std::net::Ipv4Addr) -> bool {
    let oct = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || ip.is_documentation()
        || (oct[0] == 100 && (oct[1] & 0b1100_0000) == 0b0100_0000)
        || oct[0] == 0
}

/// Returns true if an IPv6 address is non-public (loopback, unspecified, multicast,
/// unique-local fc00::/7, link-local fe80::/10, or IPv4-mapped non-public).
fn is_non_public_ipv6(ip: std::net::Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_non_public_ipv4(v4);
    }
    let seg0 = ip.segments()[0];
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || (seg0 & 0xfe00) == 0xfc00
        || (seg0 & 0xffc0) == 0xfe80
}

/// Strictly validates a custom DNS-over-HTTPS (DoH) resolver URL.
/// Requires https://, a public hostname or public IP, no embedded credentials,
/// no whitespace/control/quote characters, and length <= 512.
pub fn validate_doh_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Custom DoH URL cannot be empty.".to_string());
    }
    if trimmed.len() > 512 {
        return Err("Custom DoH URL must be 512 characters or fewer.".to_string());
    }
    if trimmed.chars().any(|c| c.is_control() || c.is_whitespace() || matches!(c, '"' | '\'' | '\\' | ';')) {
        return Err("Custom DoH URL contains invalid characters.".to_string());
    }
    let parsed = url::Url::parse(trimmed)
        .map_err(|_| "Custom DoH URL must be a valid https:// URL.".to_string())?;
    if parsed.scheme() != "https" {
        return Err("Custom DoH URL must use https://.".to_string());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("Custom DoH URL cannot contain credentials.".to_string());
    }
    match parsed.host() {
        Some(url::Host::Domain(dom)) => {
            let lower = dom.trim_end_matches('.').to_ascii_lowercase();
            if lower.is_empty()
                || lower == "localhost"
                || lower.ends_with(".localhost")
                || lower.ends_with(".local")
                || lower.ends_with(".internal")
                || !lower.contains('.')
            {
                return Err("Custom DoH URL must use a public domain name.".to_string());
            }
            if lower.chars().any(|c| !(c.is_ascii_alphanumeric() || c == '.' || c == '-')) {
                return Err("Custom DoH hostname contains invalid characters.".to_string());
            }
        }
        Some(url::Host::Ipv4(ip)) => {
            if is_non_public_ipv4(ip) {
                return Err("Custom DoH URL cannot point to a private or local IP address.".to_string());
            }
        }
        Some(url::Host::Ipv6(ip)) => {
            if is_non_public_ipv6(ip) {
                return Err("Custom DoH URL cannot point to a private or local IPv6 address.".to_string());
            }
        }
        None => {
            return Err("Custom DoH URL must include a valid host.".to_string());
        }
    }
    Ok(parsed.as_str().to_string())
}

/// Resolves a DoH provider preset or validated custom URL into a DoH template URL.
/// Returns None when DoH is off or invalid.
pub fn resolve_doh_template(provider: &str, custom_url: &str) -> Option<String> {
    match provider.trim() {
        "cloudflare" => Some("https://cloudflare-dns.com/dns-query".to_string()),
        "quad9" => Some("https://dns.quad9.net/dns-query".to_string()),
        "mullvad" => Some("https://dns.mullvad.net/dns-query".to_string()),
        "adguard" => Some("https://dns.adguard-dns.com/dns-query".to_string()),
        "custom" => validate_doh_url(custom_url).ok(),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedProxy {
    pub scheme: String,
    pub host: String,
    pub port: u16,
    pub bypass_list: Vec<String>,
}

/// Sanitizes a comma- or semicolon-separated proxy bypass list (e.g. "localhost,127.0.0.1").
/// Rejects argument injection characters, whitespace, control characters, and overlong entries.
pub fn sanitize_proxy_bypass_list(raw: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for part in raw.split(|c| c == ',' || c == ';') {
        let entry = part.trim();
        if entry.is_empty() {
            continue;
        }
        if entry.len() > 253 {
            return Err("Proxy bypass entry is too long.".to_string());
        }
        if entry.starts_with("--")
            || entry.chars().any(|c| {
                c.is_control()
                    || c.is_whitespace()
                    || !(c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '*' | '[' | ']' | '/'))
            })
        {
            return Err(format!("Invalid proxy bypass entry: {}", entry));
        }
        if out.len() >= 32 {
            break;
        }
        out.push(entry.to_string());
    }
    Ok(out)
}

fn validate_proxy_host(raw: &str) -> Result<String, String> {
    let host = raw.trim();
    if host.is_empty() {
        return Err("Proxy host cannot be empty.".to_string());
    }
    if host.len() > 253 {
        return Err("Proxy host is too long.".to_string());
    }
    if host.starts_with('-')
        || host.contains("--")
        || host.chars().any(|c| {
            c.is_control()
                || c.is_whitespace()
                || !(c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']'))
        })
    {
        return Err("Proxy host contains invalid characters.".to_string());
    }
    if host.starts_with('[') || host.ends_with(']') {
        let inner = host
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'))
            .ok_or_else(|| "Invalid IPv6 proxy host.".to_string())?;
        inner
            .parse::<std::net::Ipv6Addr>()
            .map_err(|_| "Invalid IPv6 proxy host.".to_string())?;
        return Ok(host.to_string());
    }
    if host.contains(':') {
        host.parse::<std::net::Ipv6Addr>()
            .map_err(|_| "Invalid proxy host.".to_string())?;
        return Ok(format!("[{}]", host));
    }
    Ok(host.to_string())
}

/// Validates opt-in VPN / Proxy routing configuration.
/// Returns Ok(None) when mode is "off". Supports "local_socks", "custom_proxy",
/// and legacy "socks5" / "http" modes.
pub fn validate_proxy_config(
    mode: &str,
    scheme: &str,
    host: &str,
    port: u16,
    bypass_raw: &str,
) -> Result<Option<ValidatedProxy>, String> {
    let m = mode.trim();
    if m.is_empty() || m == "off" {
        return Ok(None);
    }
    let resolved_scheme = match m {
        "local_socks" | "socks5" => "socks5",
        "http" => "http",
        "custom_proxy" => match scheme.trim() {
            "socks5" => "socks5",
            "http" => "http",
            "https" => "https",
            _ => return Err("Proxy scheme must be socks5, http, or https.".to_string()),
        },
        _ => return Err("Unknown proxy mode.".to_string()),
    };
    if port == 0 {
        return Err("Proxy port must be between 1 and 65535.".to_string());
    }
    let host_input = if m == "local_socks" && host.trim().is_empty() {
        "127.0.0.1"
    } else {
        host
    };
    let clean_host = validate_proxy_host(host_input)?;
    let bypass_list = sanitize_proxy_bypass_list(bypass_raw)?;
    Ok(Some(ValidatedProxy {
        scheme: resolved_scheme.to_string(),
        host: clean_host,
        port,
        bypass_list,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_segment_blocks_path_traversal() {
        assert!(is_safe_locale_segment("en"));
        assert!(is_safe_locale_segment("en_US"));
        assert!(is_safe_locale_segment("pt-BR"));
        for bad in ["", "..", "../en", "../../Windows", "en/us", "en\\us", "en.json", "a".repeat(25).as_str()] {
            assert!(!is_safe_locale_segment(bad), "should reject locale: {bad}");
        }
    }

    #[test]
    fn user_save_path_requires_absolute_allowed_extension() {
        #[cfg(windows)]
        let good = r"C:\Users\Public\Documents\shot.png";
        #[cfg(not(windows))]
        let good = "/tmp/shot.png";
        assert!(is_safe_user_save_path(good, &["png"]));
        assert!(!is_safe_user_save_path("shot.png", &["png"]));
        assert!(!is_safe_user_save_path(good, &["pdf"]));
        #[cfg(windows)]
        {
            assert!(!is_safe_user_save_path(r"C:\Users\Public\..\Windows\shot.png", &["png"]));
            assert!(!is_safe_user_save_path(r"\\server\share\shot.png", &["png"]));
        }
        #[cfg(not(windows))]
        {
            assert!(!is_safe_user_save_path("/tmp/../etc/shot.png", &["png"]));
        }
        assert!(!is_safe_user_save_path("", &["png"]));
        assert!(is_safe_user_read_path(good, &["png"]));
        assert!(!is_safe_user_read_path("notes.json", &["json"]));
        #[cfg(windows)]
        {
            assert!(is_safe_user_abs_path(r"C:\Users\Public\Documents\ext"));
            assert!(!is_safe_user_abs_path(r"C:\Users\Public\..\Windows\ext"));
        }
        #[cfg(not(windows))]
        {
            assert!(is_safe_user_abs_path("/tmp/ext"));
            assert!(!is_safe_user_abs_path("/tmp/../etc/ext"));
            assert!(!is_safe_user_abs_path("relative/ext"));
        }
        #[cfg(windows)]
        assert!(is_safe_user_save_path(r"C:\Users\Public\Documents\backup.moonvault", &["moonvault"]));
        #[cfg(not(windows))]
        assert!(is_safe_user_save_path("/tmp/backup.moonvault", &["moonvault"]));
    }

    #[test]
    fn extension_page_path_blocks_traversal_and_schemes() {
        assert!(is_safe_extension_page_path("popup.html"));
        assert!(is_safe_extension_page_path("ui/options.html?tab=1"));
        assert!(is_safe_extension_page_path("/popup.html"));
        for bad in [
            "",
            "../secret.html",
            "https://evil.com/popup.html",
            "javascript:alert(1)",
            "//evil.com/x",
            "ui\\popup.html",
            "popup.html\n",
        ] {
            assert!(!is_safe_extension_page_path(bad), "should reject page path: {bad}");
        }
    }

    #[test]
    fn imported_settings_preserves_security_fields_and_sanitizes_urls() {
        let mut cur = BrowserSettings::default();
        cur.download_dir = "C:\\SafeDownloads".to_string();
        cur.proxy_mode = "off".to_string();
        cur.translate_online_enabled = false;
        cur.homepage = "moon://newtab".to_string();
        cur.custom_search_url = "https://search.example/?q=%s".to_string();

        let mut imp = BrowserSettings::default();
        imp.download_dir = "C:\\Windows\\System32".to_string();
        imp.proxy_mode = "socks5".to_string();
        imp.proxy_host = "attacker.example".to_string();
        imp.proxy_port = 1080;
        imp.translate_online_enabled = true;
        imp.homepage = "javascript:alert(1)".to_string();
        imp.custom_search_url = "file:///etc/passwd".to_string();
        imp.ui_language = "zz".to_string();
        imp.translate_target_lang = "en';alert(1);//".to_string();
        imp.ui_scale = 9999;
        imp.ntp_bg_dim = 500;

        sanitize_imported_settings(&mut imp, &cur);

        assert_eq!(imp.download_dir, "C:\\SafeDownloads");
        assert_eq!(imp.proxy_mode, "off");
        assert_eq!(imp.proxy_host, "");
        assert!(!imp.translate_online_enabled);
        assert_eq!(imp.homepage, "moon://newtab");
        assert_eq!(imp.custom_search_url, "https://search.example/?q=%s");
        assert_eq!(imp.ui_language, "en");
        assert_eq!(imp.translate_target_lang, "enalert");
        assert_eq!(imp.ui_scale, 175);
        assert_eq!(imp.ntp_bg_dim, 100);
    }

    #[test]
    fn imported_ui_language_allowlist() {
        let cur = BrowserSettings::default();
        for code in ["en", "tr", "es", "ja", "zh", "hi", "de", "fr", "pt", "ru", "ko", "it"] {
            let mut imp = BrowserSettings::default();
            imp.ui_language = code.to_string();
            imp.translate_target_lang = code.to_string();
            sanitize_imported_settings(&mut imp, &cur);
            assert_eq!(imp.ui_language, code);
            assert_eq!(imp.translate_target_lang, code);
        }
        for bad in ["", "ES", "ja-JP", "../de", "fr\\..\\x", "ko<script>", "it';x='", "zh\u{0}"] {
            let mut imp = BrowserSettings::default();
            imp.ui_language = bad.to_string();
            sanitize_imported_settings(&mut imp, &cur);
            assert_eq!(imp.ui_language, "en", "{bad:?}");
        }
    }

    #[test]
    fn download_filename_sanitizer_blocks_traversal_reserved_and_overlong() {
        assert_eq!(sanitize_download_filename_strict("../../evil.pdf"), "evil.pdf");
        assert_eq!(sanitize_download_filename_strict("..\\..\\Windows\\System32\\cmd.exe"), "cmd.exe");
        assert_eq!(sanitize_download_filename_strict("C:secret.txt"), "secret.txt");
        assert_eq!(sanitize_download_filename_strict("CON"), "_CON");
        assert_eq!(sanitize_download_filename_strict("CON .txt"), "_CON .txt");
        assert_eq!(sanitize_download_filename_strict("nul.pdf"), "_nul.pdf");
        assert_eq!(sanitize_download_filename_strict("CLOCK$"), "_CLOCK$");
        assert_eq!(sanitize_download_filename_strict("com1.log"), "_com1.log");
        assert_eq!(sanitize_download_filename_strict("report . .  "), "report");
        assert_eq!(sanitize_download_filename_strict("..."), "download");
        assert_eq!(sanitize_download_filename_strict("invoice\u{202E}fdp.exe"), "invoicefdp.exe");
        let long_name = format!("{}.pdf", "a".repeat(250));
        let safe_long = sanitize_download_filename_strict(&long_name);
        assert!(safe_long.len() <= 180);
        assert!(safe_long.ends_with(".pdf"));
    }

    #[test]
    fn doh_presets_and_custom_url_validation() {
        assert_eq!(resolve_doh_template("off", ""), None);
        assert_eq!(
            resolve_doh_template("cloudflare", "").as_deref(),
            Some("https://cloudflare-dns.com/dns-query")
        );
        assert_eq!(
            resolve_doh_template("quad9", "").as_deref(),
            Some("https://dns.quad9.net/dns-query")
        );
        assert_eq!(
            resolve_doh_template("mullvad", "").as_deref(),
            Some("https://dns.mullvad.net/dns-query")
        );
        assert_eq!(
            resolve_doh_template("adguard", "").as_deref(),
            Some("https://dns.adguard-dns.com/dns-query")
        );
        assert_eq!(
            resolve_doh_template("custom", "https://dns.nextdns.io/abc123").as_deref(),
            Some("https://dns.nextdns.io/abc123")
        );
        assert!(validate_doh_url("https://1.1.1.1/dns-query").is_ok());

        let overlong = format!("https://dns.example.com/{}", "a".repeat(500));
        for bad in [
            "",
            "http://cloudflare-dns.com/dns-query",
            "file:///etc/hosts",
            "javascript:alert(1)",
            "https://localhost/dns-query",
            "https://sub.localhost/dns-query",
            "https://router.local/dns-query",
            "https://intranet/dns-query",
            "https://127.0.0.1/dns-query",
            "https://10.0.0.1/dns-query",
            "https://192.168.1.1/dns-query",
            "https://172.16.0.5/dns-query",
            "https://169.254.169.254/latest",
            "https://0.0.0.0/dns-query",
            "https://224.0.0.1/dns-query",
            "https://[::1]/dns-query",
            "https://[fe80::1]/dns-query",
            "https://[fc00::1]/dns-query",
            "https://user:pass@dns.example.com/dns-query",
            "https://dns.example.com/dns-query --evil",
            "https://dns.example.com/dns-query\" --flag",
            overlong.as_str(),
        ] {
            assert!(validate_doh_url(bad).is_err(), "should reject DoH URL: {bad}");
        }
    }

    #[test]
    fn proxy_config_validation_and_injection_rejection() {
        assert_eq!(validate_proxy_config("off", "socks5", "", 0, "").unwrap(), None);

        let local = validate_proxy_config("local_socks", "socks5", "", 9050, "localhost, 127.0.0.1")
            .unwrap()
            .unwrap();
        assert_eq!(local.scheme, "socks5");
        assert_eq!(local.host, "127.0.0.1");
        assert_eq!(local.port, 9050);
        assert_eq!(local.bypass_list, vec!["localhost", "127.0.0.1"]);

        let custom = validate_proxy_config("custom_proxy", "https", "proxy.example.com", 8443, "*.local;10.0.0.0/8")
            .unwrap()
            .unwrap();
        assert_eq!(custom.scheme, "https");
        assert_eq!(custom.host, "proxy.example.com");
        assert_eq!(custom.port, 8443);
        assert_eq!(custom.bypass_list, vec!["*.local", "10.0.0.0/8"]);

        assert!(validate_proxy_config("local_socks", "socks5", "127.0.0.1", 0, "").is_err());
        assert!(validate_proxy_config("custom_proxy", "ftp", "proxy.example.com", 1080, "").is_err());
        for bad_host in [
            "127.0.0.1 --disable-web-security",
            "proxy.example.com;evil",
            "proxy.example.com\" --flag",
            "--proxy-server=evil",
            "host\nnewline",
            "user@proxy.example.com",
        ] {
            assert!(
                validate_proxy_config("custom_proxy", "socks5", bad_host, 1080, "").is_err(),
                "should reject proxy host: {bad_host}"
            );
        }
        for bad_bypass in [
            "localhost --evil",
            "--disable-gpu",
            "localhost\" --flag",
            "localhost\n127.0.0.1",
        ] {
            assert!(
                validate_proxy_config("custom_proxy", "socks5", "127.0.0.1", 1080, bad_bypass).is_err(),
                "should reject bypass list: {bad_bypass}"
            );
        }
    }

    #[test]
    fn imported_settings_preserves_doh_and_proxy_bypass() {
        let mut cur = BrowserSettings::default();
        cur.doh_provider = "off".to_string();
        cur.custom_dns_url = String::new();
        cur.proxy_mode = "off".to_string();
        cur.proxy_scheme = "socks5".to_string();
        cur.proxy_bypass_list = String::new();

        let mut imp = BrowserSettings::default();
        imp.doh_provider = "custom".to_string();
        imp.custom_dns_url = "https://attacker.example/dns-query".to_string();
        imp.proxy_mode = "custom_proxy".to_string();
        imp.proxy_scheme = "http".to_string();
        imp.proxy_host = "attacker.example".to_string();
        imp.proxy_port = 8080;
        imp.proxy_bypass_list = "none".to_string();

        sanitize_imported_settings(&mut imp, &cur);
        assert_eq!(imp.doh_provider, "off");
        assert_eq!(imp.custom_dns_url, "");
        assert_eq!(imp.proxy_mode, "off");
        assert_eq!(imp.proxy_scheme, "socks5");
        assert_eq!(imp.proxy_bypass_list, "");
    }
}
