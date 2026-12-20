use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

const MAX_USERSCRIPTS: usize = 100;
use uuid::Uuid;

use crate::state::data_dir;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserscriptMeta {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub matches: Vec<String>,
    #[serde(default)]
    pub excludes: Vec<String>,
    #[serde(default = "default_run_at")]
    pub run_at: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub filename: String,
}

fn default_run_at() -> String {
    "document-end".to_string()
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Default)]
pub struct ParsedUserscriptHeader {
    pub name: Option<String>,
    pub version: Option<String>,
    pub description: Option<String>,
    pub matches: Vec<String>,
    pub excludes: Vec<String>,
    pub run_at: String,
}

pub fn parse_userscript_header(source: &str) -> ParsedUserscriptHeader {
    let mut parsed = ParsedUserscriptHeader {
        run_at: "document-end".to_string(),
        ..Default::default()
    };
    let mut in_header = false;
    for raw_line in source.lines() {
        let line = raw_line.trim();
        if line.starts_with("//") {
            let body = line.trim_start_matches('/').trim();
            if body == "==UserScript==" {
                in_header = true;
                continue;
            }
            if body == "==/UserScript==" {
                break;
            }
            if !in_header {
                continue;
            }
            if let Some(rest) = body.strip_prefix('@') {
                let mut parts = rest.splitn(2, |c: char| c.is_whitespace());
                let key = parts.next().unwrap_or("").trim();
                let val = parts.next().unwrap_or("").trim();
                if val.is_empty() {
                    continue;
                }
                match key {
                    "name" if parsed.name.is_none() => parsed.name = Some(val.to_string()),
                    "version" if parsed.version.is_none() => parsed.version = Some(val.to_string()),
                    "description" if parsed.description.is_none() => {
                        parsed.description = Some(val.to_string())
                    }
                    "match" | "include" => {
                        if !parsed.matches.iter().any(|m| m == val) {
                            parsed.matches.push(val.to_string());
                        }
                    }
                    "exclude" => {
                        if !parsed.excludes.iter().any(|e| e == val) {
                            parsed.excludes.push(val.to_string());
                        }
                    }
                    "run-at" => {
                        let norm = match val {
                            "document-start" => "document-start",
                            "document-idle" => "document-idle",
                            _ => "document-end",
                        };
                        parsed.run_at = norm.to_string();
                    }
                    _ => {}
                }
            }
        } else if in_header && !line.is_empty() {
            break;
        }
    }
    parsed
}

fn wildcard_glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_pi: Option<usize> = None;
    let mut star_ti: usize = 0;

    while ti < t.len() {
        if pi < p.len() && p[pi] == t[ti] {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_pi = Some(pi);
            star_ti = ti;
            pi += 1;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

pub fn url_matches_pattern(url: &str, pattern: &str) -> bool {
    let pat = pattern.trim();
    if pat.is_empty() {
        return false;
    }
    let Ok(parsed_url) = url::Url::parse(url) else {
        return false;
    };
    let scheme = parsed_url.scheme();
    if scheme != "http" && scheme != "https" {
        return false;
    }
    if pat == "<all_urls>" || pat == "*" || pat == "*://*/*" {
        return true;
    }

    // Standard @match pattern: scheme://host/path
    if let Some((pat_scheme, rest)) = pat.split_once("://") {
        let scheme_ok = pat_scheme == "*" || pat_scheme.eq_ignore_ascii_case(scheme);
        if !scheme_ok {
            return false;
        }
        let (pat_host, pat_path) = match rest.find('/') {
            Some(idx) => (&rest[..idx], &rest[idx..]),
            None => (rest, "/*"),
        };
        let url_host = parsed_url.host_str().unwrap_or("");
        let host_ok = if pat_host == "*" {
            true
        } else if let Some(suffix) = pat_host.strip_prefix("*.") {
            url_host.eq_ignore_ascii_case(suffix)
                || url_host
                    .to_ascii_lowercase()
                    .ends_with(&format!(".{}", suffix.to_ascii_lowercase()))
        } else {
            wildcard_glob_match(&pat_host.to_ascii_lowercase(), &url_host.to_ascii_lowercase())
        };
        if !host_ok {
            return false;
        }
        let mut full_path = parsed_url.path().to_string();
        if let Some(q) = parsed_url.query() {
            full_path.push('?');
            full_path.push_str(q);
        }
        return wildcard_glob_match(pat_path, &full_path);
    }

    // Fallback glob match for @include patterns
    wildcard_glob_match(pat, url)
}

pub fn script_matches_url(meta: &UserscriptMeta, url: &str) -> bool {
    if !meta.enabled {
        return false;
    }
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return false;
    }
    if meta.matches.is_empty() {
        return false;
    }
    let matched = meta.matches.iter().any(|p| url_matches_pattern(url, p));
    if !matched {
        return false;
    }
    !meta.excludes.iter().any(|p| url_matches_pattern(url, p))
}

pub fn wrap_userscript_iife(name: &str, source: &str) -> String {
    let safe_name = serde_json::to_string(name).unwrap_or_else(|_| "\"Userscript\"".to_string());
    format!(
        "(function(){{\"use strict\";try{{\n{}\n}}catch(e){{console.error('[MoonBrowser Userscript ' + {} + ']', e);}}}})();",
        source, safe_name
    )
}

fn sanitize_filename(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = clean.trim_matches('.');
    let base = if trimmed.is_empty() { "script" } else { trimmed };
    if base.ends_with(".user.js") {
        base.to_string()
    } else if base.ends_with(".js") {
        format!("{}.user.js", base.trim_end_matches(".js"))
    } else {
        format!("{}.user.js", base)
    }
}

pub fn is_safe_script_filename(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 160
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains("..")
        && !name.chars().any(|c| c.is_control())
}

pub struct UserscriptManager {
    scripts: Mutex<Vec<UserscriptMeta>>,
    source_cache: Mutex<HashMap<String, String>>,
}

impl UserscriptManager {
    pub fn empty() -> Self {
        Self {
            scripts: Mutex::new(Vec::new()),
            source_cache: Mutex::new(HashMap::new()),
        }
    }

    pub fn load() -> Self {
        let idx_path = Self::index_path();
        let list: Vec<UserscriptMeta> = fs::read_to_string(&idx_path)
            .ok()
            .and_then(|raw| serde_json::from_str::<Vec<UserscriptMeta>>(&raw).ok())
            .unwrap_or_default()
            .into_iter()
            .filter(|s| is_safe_script_filename(&s.filename))
            .take(MAX_USERSCRIPTS)
            .collect();
        Self {
            scripts: Mutex::new(list),
            source_cache: Mutex::new(HashMap::new()),
        }
    }

    pub fn dir() -> PathBuf {
        data_dir().join("userscripts")
    }

    fn index_path() -> PathBuf {
        Self::dir().join("index.json")
    }

    fn persist_list(list: &[UserscriptMeta]) {
        let dir = Self::dir();
        if fs::create_dir_all(&dir).is_ok() {
            if let Ok(json) = serde_json::to_string_pretty(list) {
                let _ = fs::write(Self::index_path(), json);
            }
        }
    }

    pub fn has_enabled_scripts(&self) -> bool {
        self.scripts.lock().unwrap().iter().any(|s| s.enabled)
    }

    pub fn list(&self) -> Vec<UserscriptMeta> {
        self.scripts.lock().unwrap().clone()
    }

    pub fn save_script(
        &self,
        source: String,
        filename_hint: Option<String>,
    ) -> Result<UserscriptMeta, String> {
        let trimmed = source.trim();
        if trimmed.is_empty() {
            return Err("Userscript source is empty".to_string());
        }
        if trimmed.len() > 2 * 1024 * 1024 {
            return Err("Userscript exceeds 2 MB size limit".to_string());
        }
        if self.scripts.lock().unwrap().len() >= MAX_USERSCRIPTS {
            return Err(format!("Maximum of {} userscripts reached", MAX_USERSCRIPTS));
        }
        let header = parse_userscript_header(trimmed);
        let fallback_name = filename_hint
            .as_deref()
            .and_then(|f| std::path::Path::new(f).file_name().and_then(|n| n.to_str()))
            .map(|n| n.trim_end_matches(".user.js").trim_end_matches(".js").to_string())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| "Untitled Userscript".to_string());
        let name = header.name.unwrap_or(fallback_name);
        let id = format!("us-{}", &Uuid::new_v4().to_string()[..8]);
        let fname = format!("{}-{}", id, sanitize_filename(filename_hint.as_deref().unwrap_or(&name)));
        let dir = Self::dir();
        fs::create_dir_all(&dir).map_err(|e| format!("Failed to create userscripts directory: {}", e))?;
        fs::write(dir.join(&fname), source.as_bytes())
            .map_err(|e| format!("Failed to save userscript file: {}", e))?;

        let matches = if header.matches.is_empty() {
            vec!["*://*/*".to_string()]
        } else {
            header.matches
        };

        let meta = UserscriptMeta {
            id,
            name,
            version: header.version.unwrap_or_else(|| "1.0".to_string()),
            description: header.description.unwrap_or_default(),
            matches,
            excludes: header.excludes,
            run_at: header.run_at,
            enabled: true,
            filename: fname,
        };

        let mut list = self.scripts.lock().unwrap();
        list.push(meta.clone());
        Self::persist_list(&list);
        Ok(meta)
    }

    pub fn toggle_script(&self, id: &str, enabled: bool) -> Vec<UserscriptMeta> {
        let mut list = self.scripts.lock().unwrap();
        if let Some(s) = list.iter_mut().find(|s| s.id == id) {
            s.enabled = enabled;
            Self::persist_list(&list);
        }
        list.clone()
    }

    pub fn delete_script(&self, id: &str) -> Vec<UserscriptMeta> {
        let mut list = self.scripts.lock().unwrap();
        if let Some(pos) = list.iter().position(|s| s.id == id) {
            let removed = list.remove(pos);
            if is_safe_script_filename(&removed.filename) {
                let _ = fs::remove_file(Self::dir().join(&removed.filename));
            }
            self.source_cache.lock().unwrap().remove(&removed.filename);
            Self::persist_list(&list);
        }
        list.clone()
    }

    pub fn scripts_for_url(&self, url: &str, run_at_filter: &[&str]) -> Vec<String> {
        if !url.starts_with("http://") && !url.starts_with("https://") {
            return Vec::new();
        }
        let matching: Vec<(String, String)> = {
            let list = self.scripts.lock().unwrap();
            list.iter()
                .filter(|s| {
                    run_at_filter.iter().any(|r| *r == s.run_at.as_str())
                        && script_matches_url(s, url)
                })
                .map(|s| (s.name.clone(), s.filename.clone()))
                .collect()
        };
        if matching.is_empty() {
            return Vec::new();
        }
        let dir = Self::dir();
        let mut payloads = Vec::with_capacity(matching.len());
        for (name, fname) in matching {
            if !is_safe_script_filename(&fname) {
                continue;
            }
            let cached = self.source_cache.lock().unwrap().get(&fname).cloned();
            let code = match cached {
                Some(c) => c,
                None => match fs::read_to_string(dir.join(&fname)) {
                    Ok(c) => {
                        self.source_cache.lock().unwrap().insert(fname.clone(), c.clone());
                        c
                    }
                    Err(_) => continue,
                },
            };
            payloads.push(wrap_userscript_iife(&name, &code));
        }
        payloads
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_userscript_header_directives() {
        let src = r#"
// ==UserScript==
// @name        Dark Helper
// @version     2.1.0
// @description Tweaks contrast on example pages
// @match       https://*.example.com/*
// @include     http://docs.example.org/*
// @exclude     https://admin.example.com/*
// @run-at      document-start
// ==/UserScript==
console.log('hi');
"#;
        let h = parse_userscript_header(src);
        assert_eq!(h.name.as_deref(), Some("Dark Helper"));
        assert_eq!(h.version.as_deref(), Some("2.1.0"));
        assert_eq!(h.description.as_deref(), Some("Tweaks contrast on example pages"));
        assert_eq!(h.matches, vec!["https://*.example.com/*", "http://docs.example.org/*"]);
        assert_eq!(h.excludes, vec!["https://admin.example.com/*"]);
        assert_eq!(h.run_at, "document-start");
    }

    #[test]
    fn rejects_unsafe_script_filenames() {
        assert!(is_safe_script_filename("us-12345678-helper.user.js"));
        assert!(!is_safe_script_filename("../settings.json"));
        assert!(!is_safe_script_filename("sub/script.user.js"));
        assert!(!is_safe_script_filename("sub\\script.user.js"));
        assert!(!is_safe_script_filename(""));
    }

    #[test]
    fn matches_and_excludes_urls_accurately() {
        let meta = UserscriptMeta {
            id: "us-1".into(),
            name: "Test".into(),
            version: "1.0".into(),
            description: String::new(),
            matches: vec!["https://*.example.com/*".into(), "http://localhost/*".into()],
            excludes: vec!["https://admin.example.com/*".into()],
            run_at: "document-end".into(),
            enabled: true,
            filename: "test.user.js".into(),
        };
        assert!(script_matches_url(&meta, "https://example.com/page"));
        assert!(script_matches_url(&meta, "https://sub.example.com/a/b?x=1"));
        assert!(!script_matches_url(&meta, "https://admin.example.com/panel"));
        assert!(!script_matches_url(&meta, "http://example.com/page"));
        assert!(!script_matches_url(&meta, "moon://settings"));
        assert!(!script_matches_url(&meta, "file:///etc/passwd"));
        assert!(url_matches_pattern("https://news.ycombinator.com/", "<all_urls>"));
        assert!(url_matches_pattern("https://a.b.com/x", "*://*/*"));
    }

    #[test]
    fn wraps_script_in_isolated_iife() {
        let wrapped = wrap_userscript_iife("Sample", "window.__x = 1;");
        assert!(wrapped.starts_with("(function(){\"use strict\";try{"));
        assert!(wrapped.contains("window.__x = 1;"));
        assert!(wrapped.ends_with("})();"));
    }
}
