//! Engine folder hand-over on restart.
//!
//! The web engine runs one browser process per engine (user data) folder, and every window that
//! opens that folder joins the browser process that is already running there. When MoonBrowser
//! restarts quickly (Relaunch, an update, or closing and reopening at once), the previous
//! instance's browser process can still be shutting down when the new instance opens the same
//! folder. The new window then joins that old process instead of starting its own. Its parent
//! (the previous moonbrowser.exe) is gone, so Windows Task Manager cannot nest it, or the
//! processes it starts, under MoonBrowser: they show up as separate engine rows for the whole
//! session.
//!
//! While its browser process runs, the engine keeps `EBWebView\lockfile` in the folder open
//! with a share mode that refuses other writers, and the file goes away when it closes. Before
//! the window is built, MoonBrowser waits a short, bounded time for that lock to be released,
//! so the engine it starts is its own child process. A normal start finds no lock and does not
//! wait. Nothing about the engine's sandbox, profiles or arguments changes.

#![cfg_attr(not(windows), allow(dead_code))]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Longest time startup waits for a previous instance's engine to finish shutting down.
pub const HANDOVER_TIMEOUT: Duration = Duration::from_secs(5);
/// How often the lock is checked while waiting.
pub const HANDOVER_POLL: Duration = Duration::from_millis(100);

/// The engine's lock file inside an engine (user data) folder.
pub fn engine_lockfile(engine_folder: &Path) -> PathBuf {
    engine_folder.join("EBWebView").join("lockfile")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockState {
    /// No browser process holds the folder.
    Free,
    /// A browser process still has the folder open.
    Held,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandoverOutcome {
    /// The folder was free on the first check.
    FreeAtStart,
    /// The folder became free after this long.
    FreedAfter(Duration),
    /// The folder was still held when the time ran out; startup goes on regardless.
    TimedOut,
}

/// True when the error means another process holds the file open without sharing it.
fn is_sharing_violation(err: &std::io::Error) -> bool {
    // ERROR_SHARING_VIOLATION (32) and ERROR_LOCK_VIOLATION (33).
    cfg!(windows) && matches!(err.raw_os_error(), Some(32) | Some(33))
}

/// Checks whether a browser process still holds the engine lock file. Only a sharing
/// violation counts as held: a missing file, or any other error, never delays startup.
pub fn probe_lockfile(lockfile: &Path) -> LockState {
    match std::fs::OpenOptions::new().write(true).open(lockfile) {
        Ok(_) => LockState::Free,
        Err(e) if is_sharing_violation(&e) => LockState::Held,
        Err(_) => LockState::Free,
    }
}

/// Waits until `probe` reports the folder free, or `timeout` has passed. `sleep` is called
/// between checks, so tests can run without real waiting.
pub fn wait_for_handover<P, S>(
    timeout: Duration,
    poll: Duration,
    mut probe: P,
    mut sleep: S,
) -> HandoverOutcome
where
    P: FnMut() -> LockState,
    S: FnMut(Duration),
{
    if probe() == LockState::Free {
        return HandoverOutcome::FreeAtStart;
    }
    let poll = poll.max(Duration::from_millis(1));
    let mut waited = Duration::ZERO;
    while waited < timeout {
        let step = poll.min(timeout - waited);
        sleep(step);
        waited += step;
        if probe() == LockState::Free {
            return HandoverOutcome::FreedAfter(waited);
        }
    }
    HandoverOutcome::TimedOut
}

/// Waits, up to [`HANDOVER_TIMEOUT`], for a previous instance's engine to release
/// `engine_folder`, so this instance starts its own engine as its own child process.
pub fn wait_for_engine_folder(engine_folder: &Path) -> HandoverOutcome {
    let lockfile = engine_lockfile(engine_folder);
    let started = Instant::now();
    let outcome = wait_for_handover(
        HANDOVER_TIMEOUT,
        HANDOVER_POLL,
        || probe_lockfile(&lockfile),
        std::thread::sleep,
    );
    if outcome == HandoverOutcome::TimedOut {
        eprintln!(
            "Engine folder still in use after {} ms; starting anyway.",
            started.elapsed().as_millis()
        );
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn lockfile_is_inside_the_engine_subfolder() {
        let p = engine_lockfile(Path::new("data"));
        assert!(p.ends_with(Path::new("EBWebView").join("lockfile")));
        assert!(p.starts_with("data"));
    }

    #[test]
    fn a_free_folder_never_waits() {
        let slept = Cell::new(Duration::ZERO);
        let out = wait_for_handover(
            HANDOVER_TIMEOUT,
            HANDOVER_POLL,
            || LockState::Free,
            |d| slept.set(slept.get() + d),
        );
        assert_eq!(out, HandoverOutcome::FreeAtStart);
        assert_eq!(slept.get(), Duration::ZERO);
    }

    #[test]
    fn waits_until_the_previous_engine_lets_go() {
        let checks = Cell::new(0u32);
        let slept = Cell::new(Duration::ZERO);
        let out = wait_for_handover(
            Duration::from_secs(5),
            Duration::from_millis(100),
            || {
                checks.set(checks.get() + 1);
                if checks.get() > 4 {
                    LockState::Free
                } else {
                    LockState::Held
                }
            },
            |d| slept.set(slept.get() + d),
        );
        assert_eq!(out, HandoverOutcome::FreedAfter(Duration::from_millis(400)));
        assert_eq!(slept.get(), Duration::from_millis(400));
    }

    #[test]
    fn a_stuck_lock_gives_up_at_the_time_limit() {
        let slept = Cell::new(Duration::ZERO);
        let out = wait_for_handover(
            Duration::from_millis(1050),
            Duration::from_millis(100),
            || LockState::Held,
            |d| slept.set(slept.get() + d),
        );
        assert_eq!(out, HandoverOutcome::TimedOut);
        assert_eq!(slept.get(), Duration::from_millis(1050));
    }

    #[test]
    fn a_missing_lockfile_is_free() {
        let dir = std::env::temp_dir().join(format!("moon-engine-lock-{}", uuid::Uuid::new_v4()));
        assert_eq!(probe_lockfile(&engine_lockfile(&dir)), LockState::Free);
        assert_eq!(wait_for_engine_folder(&dir), HandoverOutcome::FreeAtStart);
    }

    #[test]
    fn a_leftover_unlocked_lockfile_is_free() {
        let dir = std::env::temp_dir().join(format!("moon-engine-lock-{}", uuid::Uuid::new_v4()));
        let lock = engine_lockfile(&dir);
        std::fs::create_dir_all(lock.parent().unwrap()).unwrap();
        std::fs::write(&lock, b"").unwrap();
        assert_eq!(probe_lockfile(&lock), LockState::Free);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Holds the lock file the way the engine does (other processes may read, not write) and
    /// checks that it reads as held until it is closed.
    #[cfg(windows)]
    #[test]
    fn a_lock_held_like_the_engine_holds_it_reads_as_held() {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 0x1;
        let dir = std::env::temp_dir().join(format!("moon-engine-lock-{}", uuid::Uuid::new_v4()));
        let lock = engine_lockfile(&dir);
        std::fs::create_dir_all(lock.parent().unwrap()).unwrap();
        let held = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .share_mode(FILE_SHARE_READ)
            .open(&lock)
            .unwrap();
        assert_eq!(probe_lockfile(&lock), LockState::Held);
        let out = wait_for_handover(
            Duration::from_millis(300),
            Duration::from_millis(100),
            || probe_lockfile(&lock),
            |_| {},
        );
        assert_eq!(out, HandoverOutcome::TimedOut);
        drop(held);
        assert_eq!(probe_lockfile(&lock), LockState::Free);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
