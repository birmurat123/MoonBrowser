//! Browser extensions (Windows / WebView2 only).
//!
//! Packages come from the supported extension store websites over HTTPS
//! (allowlisted hosts and redirects only), or from a local .crx / .zip / unpacked folder. They
//! are unpacked into MoonBrowser's data folder and loaded into the normal browsing profile.
//! Private tabs and the Ghost Window never load extensions.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ExtensionRecord {
    /// Folder name under extensions/ (stable, chosen by MoonBrowser)
    pub key: String,
    /// Id assigned by the web engine once loaded ("" until then)
    #[serde(default)]
    pub engine_id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    /// "chrome" | "opera" | "edge" | "local"
    pub source: String,
    #[serde(default)]
    pub store_id: String,
    pub enabled: bool,
    /// Popup page path inside the extension (from the manifest), "" if none
    #[serde(default)]
    pub popup: String,
    /// Options page path inside the extension, "" if none
    #[serde(default)]
    pub options: String,
    #[serde(default)]
    pub permissions: Vec<String>,
    pub installed_at: i64,
}

pub fn ext_root() -> PathBuf {
    crate::state::data_dir().join("extensions")
}

fn registry_path() -> PathBuf {
    ext_root().join("registry.json")
}

pub fn load_registry() -> Vec<ExtensionRecord> {
    std::fs::read_to_string(registry_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_registry(list: &[ExtensionRecord]) {
    let _ = std::fs::create_dir_all(ext_root());
    if let Ok(s) = serde_json::to_string_pretty(list) {
        let tmp = registry_path().with_extension("json.tmp");
        if std::fs::write(&tmp, s).is_ok() {
            let _ = std::fs::rename(&tmp, registry_path());
        }
    }
}

/// Where a store link points: (source, id_or_slug, package download URL).
pub fn parse_store_input(input: &str) -> Result<(String, String, String), String> {
    let t = input.trim();
    let is_chrome_id = |s: &str| s.len() == 32 && s.chars().all(|c| ('a'..='p').contains(&c));
    let chrome_url = |id: &str| {
        format!(
            "https://clients2.google.com/service/update2/crx?response=redirect&prodversion=131.0.0.0&acceptformat=crx2,crx3&x=id%3D{}%26uc",
            id
        )
    };
    if is_chrome_id(t) {
        return Ok(("chrome".into(), t.into(), chrome_url(t)));
    }
    let u = url::Url::parse(t).map_err(|_| "Paste a link from the Chrome Web Store, Opera add-ons or Edge Add-ons.".to_string())?;
    if u.scheme() != "https" {
        return Err("Store links must use https://".into());
    }
    let host = u.host_str().unwrap_or("").to_ascii_lowercase();
    let segs: Vec<&str> = u.path_segments().map(|s| s.filter(|p| !p.is_empty()).collect()).unwrap_or_default();
    if host == "chromewebstore.google.com" || host == "chrome.google.com" {
        if let Some(id) = segs.iter().rev().find(|s| is_chrome_id(s)) {
            return Ok(("chrome".into(), (*id).into(), chrome_url(id)));
        }
        return Err("Could not find the extension id in that Chrome Web Store link.".into());
    }
    if host == "microsoftedge.microsoft.com" {
        if let Some(id) = segs.iter().rev().find(|s| is_chrome_id(s)) {
            return Ok((
                "edge".into(),
                (*id).into(),
                format!(
                    "https://edge.microsoft.com/extensionwebstorebase/v1/crx?response=redirect&x=id%3D{}%26installsource%3Dondemand%26uc",
                    id
                ),
            ));
        }
        return Err("Could not find the extension id in that Edge Add-ons link.".into());
    }
    if host == "addons.opera.com" {
        if let Some(pos) = segs.iter().position(|s| *s == "details") {
            if let Some(slug) = segs.get(pos + 1) {
                let ok = slug.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
                if ok && !slug.is_empty() {
                    return Ok((
                        "opera".into(),
                        (*slug).into(),
                        format!("https://addons.opera.com/extensions/download/{}/", slug),
                    ));
                }
            }
        }
        return Err("Open the add-on's page on addons.opera.com and paste that link.".into());
    }
    Err("Only Chrome Web Store, Opera add-ons and Edge Add-ons links are supported.".into())
}

/// Package hosts the stores redirect to.
pub fn is_allowed_package_host(host: &str) -> bool {
    let h = host.to_ascii_lowercase();
    const EXACT: &[&str] = &["clients2.google.com", "addons.opera.com", "edge.microsoft.com"];
    const SUFFIX: &[&str] = &[
        ".googleusercontent.com",
        ".gvt1.com",
        ".google.com",
        ".operacdn.com",
        ".opera.com",
        ".microsoft.com",
    ];
    EXACT.contains(&h.as_str()) || SUFFIX.iter().any(|s| h.ends_with(s))
}

const MAX_PACKAGE: usize = 100 * 1024 * 1024;

pub async fn download_package(url: &str) -> Result<Vec<u8>, String> {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            let ok = attempt.url().scheme() == "https"
                && attempt.url().host_str().map(is_allowed_package_host).unwrap_or(false);
            if attempt.previous().len() > 8 || !ok {
                attempt.error("redirect to an unexpected host")
            } else {
                attempt.follow()
            }
        }))
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())?;
    let mut resp = client
        .get(url)
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
        )
        .send()
        .await
        .map_err(|e| format!("Download failed: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("The store returned an error ({}). The extension may not be available.", resp.status()));
    }
    let mut out = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
        out.extend_from_slice(&chunk);
        if out.len() > MAX_PACKAGE {
            return Err("Extension package is too large.".into());
        }
    }
    Ok(out)
}

/// The ZIP payload inside a CRX2/CRX3 file (or the bytes themselves if already a ZIP).
pub fn crx_zip_payload(bytes: &[u8]) -> Result<&[u8], String> {
    let rd = |o: usize| -> Option<usize> {
        bytes.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
    };
    if bytes.starts_with(b"PK\x03\x04") {
        return Ok(bytes);
    }
    if !bytes.starts_with(b"Cr24") {
        return Err("Not an extension package (.crx or .zip).".into());
    }
    let start = match rd(4) {
        Some(3) => 12usize.checked_add(rd(8).ok_or("Damaged package.")?),
        Some(2) => {
            let pk = rd(8).ok_or("Damaged package.")?;
            let sig = rd(12).ok_or("Damaged package.")?;
            16usize.checked_add(pk).and_then(|v| v.checked_add(sig))
        }
        _ => None,
    }
    .ok_or("Unsupported package version.")?;
    let payload = bytes.get(start..).ok_or("Damaged package.")?;
    if !payload.starts_with(b"PK\x03\x04") {
        return Err("Damaged package.".into());
    }
    Ok(payload)
}

/// Unpack a ZIP safely (no paths outside `dest`, bounded size and file count).
#[cfg(target_os = "windows")]
pub fn extract_zip(zip_bytes: &[u8], dest: &Path) -> Result<(), String> {
    let res = extract_zip_inner(zip_bytes, dest);
    if res.is_err() {
        let _ = std::fs::remove_dir_all(dest);
    }
    res
}

#[cfg(target_os = "windows")]
fn extract_zip_inner(zip_bytes: &[u8], dest: &Path) -> Result<(), String> {
    use std::io::Read;
    let mut ar = zip::ZipArchive::new(std::io::Cursor::new(zip_bytes)).map_err(|e| format!("Damaged package: {}", e))?;
    if ar.len() > 20_000 {
        return Err("Package has too many files.".into());
    }
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    let mut total: u64 = 0;
    for i in 0..ar.len() {
        let mut f = ar.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = f.enclosed_name() else {
            return Err("Package contains an unsafe file path.".into());
        };
        let out = dest.join(rel);
        if f.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(p) = out.parent() {
            std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        let mut buf = Vec::new();
        f.by_ref().take(300 * 1024 * 1024).read_to_end(&mut buf).map_err(|e| e.to_string())?;
        total += buf.len() as u64;
        if total > 300 * 1024 * 1024 {
            return Err("Package is too large when unpacked.".into());
        }
        std::fs::write(&out, buf).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn extract_zip(_zip_bytes: &[u8], _dest: &Path) -> Result<(), String> {
    Err("Extensions are only supported on Windows.".into())
}

fn localized(dir: &Path, manifest: &serde_json::Value, raw: &str) -> String {
    let Some(key) = raw.strip_prefix("__MSG_").and_then(|r| r.strip_suffix("__")) else {
        return raw.to_string();
    };
    let raw_loc = manifest.get("default_locale").and_then(|v| v.as_str()).unwrap_or("en");
    let loc = if crate::audit_hardening::is_safe_locale_segment(raw_loc) { raw_loc } else { "en" };
    for l in [loc, "en", "en_US"] {
        let p = dir.join("_locales").join(l).join("messages.json");
        if let Ok(s) = std::fs::read_to_string(&p) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(s.trim_start_matches('\u{feff}')) {
                if let Some(obj) = v.as_object() {
                    for (k, val) in obj {
                        if k.eq_ignore_ascii_case(key) {
                            if let Some(m) = val.get("message").and_then(|m| m.as_str()) {
                                return m.to_string();
                            }
                        }
                    }
                }
            }
        }
    }
    key.to_string()
}

/// Read name, version, description, popup, options and permissions from manifest.json.
pub fn read_manifest(dir: &Path) -> Result<ExtensionRecord, String> {
    let raw = std::fs::read_to_string(dir.join("manifest.json")).map_err(|_| "manifest.json is missing.".to_string())?;
    let m: serde_json::Value =
        serde_json::from_str(raw.trim_start_matches('\u{feff}')).map_err(|_| "manifest.json is not valid.".to_string())?;
    let s = |k: &str| m.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let raw_popup = m
        .get("action")
        .or_else(|| m.get("browser_action"))
        .or_else(|| m.get("page_action"))
        .and_then(|a| a.get("default_popup"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let popup = if crate::audit_hardening::is_safe_extension_page_path(raw_popup) {
        raw_popup.trim().trim_start_matches('/').to_string()
    } else {
        String::new()
    };
    let raw_options = m
        .get("options_ui")
        .and_then(|o| o.get("page"))
        .and_then(|v| v.as_str())
        .map(|v| v.to_string())
        .unwrap_or_else(|| s("options_page"));
    let options = if crate::audit_hardening::is_safe_extension_page_path(&raw_options) {
        raw_options.trim().trim_start_matches('/').to_string()
    } else {
        String::new()
    };
    let mut permissions: Vec<String> = Vec::new();
    for k in ["permissions", "host_permissions"] {
        if let Some(arr) = m.get(k).and_then(|v| v.as_array()) {
            permissions.extend(arr.iter().filter_map(|p| p.as_str().map(|x| x.to_string())));
        }
    }
    permissions.truncate(40);
    let name = localized(dir, &m, &s("name"));
    if name.trim().is_empty() {
        return Err("Extension has no name.".into());
    }
    Ok(ExtensionRecord {
        name,
        version: s("version"),
        description: localized(dir, &m, &s("description")).chars().take(300).collect(),
        popup: popup.trim_start_matches('/').to_string(),
        options: options.trim_start_matches('/').to_string(),
        permissions,
        ..Default::default()
    })
}

/// A folder name that is safe on disk.
pub fn safe_key(source: &str, id: &str) -> String {
    let clean: String = id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(64)
        .collect();
    format!("{}-{}", source, if clean.is_empty() { uuid::Uuid::new_v4().to_string() } else { clean })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_store_links() {
        let id = "cjpalhdlnbpafiamejdnhcphjbkeiagm";
        assert_eq!(parse_store_input(id).unwrap().0, "chrome");
        let (src, sid, url) =
            parse_store_input(&format!("https://chromewebstore.google.com/detail/ublock-origin/{}", id)).unwrap();
        assert_eq!((src.as_str(), sid.as_str()), ("chrome", id));
        assert!(url.starts_with("https://clients2.google.com/"));
        let (src, slug, url) = parse_store_input("https://addons.opera.com/en/extensions/details/dark-reader/").unwrap();
        assert_eq!((src.as_str(), slug.as_str()), ("opera", "dark-reader"));
        assert_eq!(url, "https://addons.opera.com/extensions/download/dark-reader/");
        assert!(parse_store_input("http://chromewebstore.google.com/detail/x/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa").is_err());
        assert!(parse_store_input("https://evil.example/detail/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa").is_err());
    }

    #[test]
    fn package_hosts_are_allowlisted() {
        assert!(is_allowed_package_host("clients2.googleusercontent.com"));
        assert!(is_allowed_package_host("edgedl.me.gvt1.com"));
        assert!(is_allowed_package_host("addons-extensions.operacdn.com"));
        assert!(!is_allowed_package_host("evil.com"));
        assert!(!is_allowed_package_host("google.com.evil.com"));
    }

    #[test]
    fn crx3_header_is_stripped() {
        let mut v = b"Cr24".to_vec();
        v.extend_from_slice(&3u32.to_le_bytes());
        v.extend_from_slice(&4u32.to_le_bytes());
        v.extend_from_slice(b"HDR!");
        v.extend_from_slice(b"PK\x03\x04rest");
        assert_eq!(crx_zip_payload(&v).unwrap(), b"PK\x03\x04rest");
        assert!(crx_zip_payload(b"garbage").is_err());
        let mut bad = b"Cr24".to_vec();
        bad.extend_from_slice(&3u32.to_le_bytes());
        bad.extend_from_slice(&u32::MAX.to_le_bytes());
        assert!(crx_zip_payload(&bad).is_err());
    }
}
