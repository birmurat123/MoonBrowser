//! First-run consumption of optional mod choices written by the Windows NSIS installer.
//!
//! Gaming Hub and AI Hub are strictly opt-in (both OFF by default). During a fresh interactive
//! Windows installation, the installer may write `install-mods.json` into MoonBrowser's data
//! directory. On first launch, MoonBrowser reads this file once, applies any explicitly opted-in
//! mods, deletes the seed file, and records whether the installer already asked the user so the
//! first-run onboarding wizard does not nag them a second time.

use serde::Deserialize;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

const INSTALL_MODS_FILE: &str = "install-mods.json";
const MAX_SEED_BYTES: u64 = 4096;

static INSTALL_MODS_ANSWERED: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
pub struct InstallModsChoice {
    #[serde(default)]
    pub gaming: bool,
    #[serde(default)]
    pub ai: bool,
    #[serde(default)]
    pub answered: bool,
}

/// Returns `true` if the installer seed file already answered the optional mods prompt.
pub fn was_answered_by_installer() -> bool {
    INSTALL_MODS_ANSWERED.load(Ordering::Relaxed)
}

/// Read and delete `install-mods.json` from `data_dir`.
/// Returns `None` if no seed file exists. Malformed or oversized files fail safe to both OFF.
pub fn consume_install_mods(data_dir: &Path) -> Option<InstallModsChoice> {
    let path = data_dir.join(INSTALL_MODS_FILE);
    if !path.is_file() {
        return None;
    }
    let meta = std::fs::metadata(&path).ok();
    let raw = if meta.map(|m| m.len() <= MAX_SEED_BYTES).unwrap_or(false) {
        std::fs::read_to_string(&path).ok()
    } else {
        None
    };
    // Always remove the seed file once consumed so it only runs on first launch
    let _ = std::fs::remove_file(&path);

    let parsed = raw
        .as_deref()
        .and_then(|s| serde_json::from_str::<InstallModsChoice>(s.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default();
    Some(parsed)
}

/// Apply an `InstallModsChoice` onto `enabled_mods` (strictly opt-in; never enables unrequested mods).
pub fn apply_install_mods(choice: &InstallModsChoice, enabled_mods: &mut Vec<String>) {
    if choice.gaming && !enabled_mods.iter().any(|m| m == "gaming") {
        enabled_mods.push("gaming".to_string());
    }
    if choice.ai && !enabled_mods.iter().any(|m| m == "ai") {
        enabled_mods.push("ai".to_string());
    }
}

/// Startup helper called once in normal windows (never in Ghost or satellite windows).
pub fn apply_from_data_dir(state: &crate::SharedState) {
    if state.is_ghost_window || state.is_satellite {
        return;
    }
    let Some(choice) = consume_install_mods(&crate::state::data_dir()) else {
        return;
    };
    if choice.answered {
        INSTALL_MODS_ANSWERED.store(true, Ordering::Relaxed);
    }
    if choice.gaming || choice.ai {
        {
            let mut s = state.settings.lock().unwrap();
            apply_install_mods(&choice, &mut s.enabled_mods);
        }
        state.persist();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("mb_install_mods_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn missing_file_leaves_both_mods_off() {
        let dir = temp_dir("missing");
        assert_eq!(consume_install_mods(&dir), None);
        let mut mods = Vec::new();
        apply_install_mods(&InstallModsChoice::default(), &mut mods);
        assert!(mods.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn selective_opt_in_applies_only_chosen_mod_and_deletes_seed() {
        let dir = temp_dir("selective");
        let seed = dir.join(INSTALL_MODS_FILE);
        std::fs::write(&seed, r#"{"gaming":true,"ai":false,"answered":true}"#).unwrap();
        let choice = consume_install_mods(&dir).expect("should read seed");
        assert_eq!(choice, InstallModsChoice { gaming: true, ai: false, answered: true });
        assert!(!seed.exists(), "seed file must be deleted after consumption");

        let mut mods = Vec::new();
        apply_install_mods(&choice, &mut mods);
        assert_eq!(mods, vec!["gaming".to_string()]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn both_off_answered_keeps_mods_empty() {
        let dir = temp_dir("both_off");
        std::fs::write(dir.join(INSTALL_MODS_FILE), r#"{"gaming":false,"ai":false,"answered":true}"#).unwrap();
        let choice = consume_install_mods(&dir).unwrap();
        assert!(choice.answered);
        assert!(!choice.gaming && !choice.ai);
        let mut mods = Vec::new();
        apply_install_mods(&choice, &mut mods);
        assert!(mods.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn malformed_seed_fails_safe_to_both_off() {
        let dir = temp_dir("malformed");
        let seed = dir.join(INSTALL_MODS_FILE);
        std::fs::write(&seed, "{not valid json!!!").unwrap();
        let choice = consume_install_mods(&dir).unwrap();
        assert_eq!(choice, InstallModsChoice { gaming: false, ai: false, answered: false });
        assert!(!seed.exists(), "malformed seed file must still be cleaned up");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
