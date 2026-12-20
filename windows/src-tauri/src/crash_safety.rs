use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;

use crate::state::{data_dir, SavedTab, TabGroup};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SessionAutosave {
    pub saved_at: i64,
    pub active_tab_index: usize,
    pub tabs: Vec<SavedTab>,
    #[serde(default)]
    pub tab_groups: Vec<TabGroup>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CrashRecoveryInfo {
    pub saved_at: i64,
    pub tab_count: usize,
    pub preview_titles: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TabHangEvent {
    pub tab_id: String,
    pub url: String,
    pub title: String,
    pub kind: String, // "hung" | "crashed" | "browser_crashed"
}

pub fn autosave_path() -> PathBuf {
    data_dir().join("session_autosave.json")
}

pub fn lock_file_path() -> PathBuf {
    data_dir().join("session.lock")
}

/// Compute a fast fingerprint of the session so the 30-second autosave skips disk I/O when idle.
pub fn session_fingerprint(
    tabs: &[SavedTab],
    active_idx: usize,
    groups: &[TabGroup],
) -> u64 {
    let mut h = DefaultHasher::new();
    active_idx.hash(&mut h);
    for t in tabs {
        t.url.hash(&mut h);
        t.title.hash(&mut h);
        t.pinned.hash(&mut h);
        t.group_id.hash(&mut h);
    }
    for g in groups {
        g.id.hash(&mut h);
        g.name.hash(&mut h);
        g.color.hash(&mut h);
        g.collapsed.hash(&mut h);
    }
    h.finish()
}

/// Atomically write the local session autosave (tmp + rename so a mid-write crash never corrupts it).
/// Strictly local — zero telemetry or crash reports ever leave the device.
pub fn write_autosave_atomic(
    tabs: Vec<SavedTab>,
    active_tab_index: usize,
    tab_groups: Vec<TabGroup>,
) -> Result<(), String> {
    let payload = SessionAutosave {
        saved_at: crate::state::unix_now(),
        active_tab_index,
        tabs,
        tab_groups,
    };
    let path = autosave_path();
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_string(&payload).map_err(|e| e.to_string())?;
    fs::write(&tmp, json).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    Ok(())
}

/// Check on startup whether the previous normal session exited uncleanly.
/// Returns `Some(SessionAutosave)` ONLY if `session.lock` was left behind AND recoverable
/// web tabs exist in `session_autosave.json`. Always writes a fresh `session.lock` afterward.
pub fn detect_unclean_exit_and_mark_active() -> Option<SessionAutosave> {
    let lock_path = lock_file_path();
    let was_unclean = lock_path.exists();

    let recovered = if was_unclean {
        load_autosave().filter(|s| {
            s.tabs
                .iter()
                .any(|t| !t.url.is_empty() && !crate::state::is_internal_page(&t.url))
        })
    } else {
        None
    };

    // Mark current session active
    let marker = format!(
        "pid={}\nts={}\n",
        std::process::id(),
        crate::state::unix_now()
    );
    let _ = fs::write(&lock_path, marker);
    recovered
}

pub fn load_autosave() -> Option<SessionAutosave> {
    let raw = fs::read_to_string(autosave_path()).ok()?;
    serde_json::from_str::<SessionAutosave>(&raw).ok()
}

/// Remove the active-session lock file on graceful shutdown so the next launch starts cleanly.
pub fn mark_clean_exit() {
    let _ = fs::remove_file(lock_file_path());
}

pub fn build_recovery_info(saved: &SessionAutosave) -> CrashRecoveryInfo {
    let web_tabs: Vec<&SavedTab> = saved
        .tabs
        .iter()
        .filter(|t| !t.url.is_empty() && !crate::state::is_internal_page(&t.url))
        .collect();
    let preview_titles = web_tabs
        .iter()
        .take(5)
        .map(|t| {
            if t.title.is_empty() {
                t.url.clone()
            } else {
                t.title.clone()
            }
        })
        .collect();
    CrashRecoveryInfo {
        saved_at: saved.saved_at,
        tab_count: web_tabs.len(),
        preview_titles,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autosave_dirty_fingerprint_and_crash_recovery_cycle() {
        let tmp = std::env::temp_dir().join(format!("moon_crash_test_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&tmp).unwrap();
        std::env::set_var("MOON_DATA_DIR", &tmp);

        let tabs = vec![
            SavedTab {
                url: "https://example.com/".to_string(),
                title: "Example".to_string(),
                pinned: false,
                group_id: None,
                workspace_id: "general".to_string(),
                container_id: None,
            },
            SavedTab {
                url: "https://rust-lang.org/".to_string(),
                title: "Rust".to_string(),
                pinned: true,
                group_id: None,
                workspace_id: "general".to_string(),
                container_id: None,
            },
        ];
        let fp1 = session_fingerprint(&tabs, 0, &[]);
        let fp2 = session_fingerprint(&tabs, 0, &[]);
        let fp3 = session_fingerprint(&tabs, 1, &[]);
        assert_eq!(fp1, fp2);
        assert_ne!(fp1, fp3);

        // First launch (clean): no lock exists -> returns None and creates lock
        assert!(detect_unclean_exit_and_mark_active().is_none());
        assert!(lock_file_path().exists());

        // Write 30s autosave snapshot
        write_autosave_atomic(tabs.clone(), 1, vec![]).unwrap();

        // Simulate crash (do NOT call mark_clean_exit) -> next launch recovers 2 tabs!
        let rec = detect_unclean_exit_and_mark_active().expect("Should recover crashed session");
        assert_eq!(rec.tabs.len(), 2);
        assert_eq!(rec.active_tab_index, 1);
        let info = build_recovery_info(&rec);
        assert_eq!(info.tab_count, 2);

        // Graceful shutdown clears lock -> next launch has no crash recovery
        mark_clean_exit();
        assert!(!lock_file_path().exists());
        assert!(detect_unclean_exit_and_mark_active().is_none());

        mark_clean_exit();
        std::env::remove_var("MOON_DATA_DIR");
        let _ = fs::remove_dir_all(&tmp);
    }
}
