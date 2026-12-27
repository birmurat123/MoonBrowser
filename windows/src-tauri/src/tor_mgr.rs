use serde::Serialize;
use std::io::{BufRead, BufReader};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};
use uuid::Uuid;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
#[cfg(windows)]
const DETACHED_PROCESS: u32 = 0x0000_0008;
#[cfg(windows)]
const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;

const GHOST_LOCK_FILE: &str = "ghost.pid";
const GHOST_STALE_AFTER: Duration = Duration::from_secs(120);
const GHOST_CLEANUP_FLAG: &str = "--cleanup-ghost-dir";

#[derive(Debug, Clone, Serialize)]
pub struct GhostTorStatus {
    pub active: bool,
    pub ready: bool,
    pub progress: u8,
    pub socks_port: u16,
    pub message: String,
    pub error: Option<String>,
}

impl Default for GhostTorStatus {
    fn default() -> Self {
        Self {
            active: false,
            ready: false,
            progress: 0,
            socks_port: 0,
            message: String::new(),
            error: None,
        }
    }
}

type ReadyCallback = Box<dyn Fn(AppHandle) + Send + Sync>;

pub struct GhostTorDaemon {
    pub socks_port: u16,
    pub data_dir: PathBuf,
    pub profile_dir: PathBuf,
    session_dir: PathBuf,
    child: Mutex<Option<Child>>,
    cleanup_started: AtomicBool,
    pub status: Arc<Mutex<GhostTorStatus>>,
    emitter: Arc<Mutex<Option<AppHandle>>>,
    on_ready: Arc<Mutex<Option<ReadyCallback>>>,
}

impl GhostTorDaemon {
    /// Locate bundled `tor.exe` (Windows) or bundled/system `tor` (Linux).
    pub fn find_tor_binary() -> Option<PathBuf> {
        let mut candidates: Vec<PathBuf> = Vec::new();
        #[cfg(windows)]
        let bin_name = "tor.exe";
        #[cfg(not(windows))]
        let bin_name = "tor";

        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                candidates.push(dir.join("resources").join("tor").join(bin_name));
                candidates.push(dir.join("tor").join(bin_name));
                candidates.push(dir.join(bin_name));
            }
        }
        // Dev fallback (excluded from release binaries to avoid embedding build paths)
        #[cfg(debug_assertions)]
        candidates.push(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("resources")
                .join("tor")
                .join(bin_name),
        );
        #[cfg(not(windows))]
        {
            candidates.push(PathBuf::from("/usr/bin/tor"));
            candidates.push(PathBuf::from("/usr/sbin/tor"));
            candidates.push(PathBuf::from("/usr/local/bin/tor"));
            if let Ok(path_var) = std::env::var("PATH") {
                for dir in path_var.split(':') {
                    if !dir.is_empty() {
                        candidates.push(PathBuf::from(dir).join("tor"));
                    }
                }
            }
        }
        candidates.into_iter().find(|p| p.is_file())
    }

    /// Spawn Tor on a free ephemeral localhost SOCKS5 port with zero persistent storage.
    pub fn start() -> Result<Arc<Self>, String> {
        #[cfg(windows)]
        let missing_msg = "Bundled tor.exe was not found in MoonBrowser resources.".to_string();
        #[cfg(not(windows))]
        let missing_msg =
            "Tor binary was not found. Install it (e.g. 'sudo apt install tor') to use Ghost Window."
                .to_string();
        let tor_bin = Self::find_tor_binary().ok_or(missing_msg)?;

        let listener = TcpListener::bind("127.0.0.1:0")
            .map_err(|e| format!("Failed to allocate local SOCKS5 port: {}", e))?;
        let socks_port = listener
            .local_addr()
            .map_err(|e| format!("Failed to inspect local port: {}", e))?
            .port();
        drop(listener);

        let session_id = Uuid::new_v4().to_string();
        let base_tmp = std::env::temp_dir().join(format!("MoonGhost-{}", session_id));
        let data_dir = base_tmp.join("tor-data");
        let profile_dir = base_tmp.join("wv-profile");
        let _ = std::fs::create_dir_all(&data_dir);
        let _ = std::fs::create_dir_all(&profile_dir);
        let _ = write_ghost_session_lock(&base_tmp, std::process::id());
        spawn_ghost_cleanup_helper(&base_tmp, std::process::id());

        let mut cmd = Command::new(&tor_bin);
        cmd.arg("--SocksPort")
            .arg(format!("127.0.0.1:{}", socks_port))
            .arg("--DataDirectory")
            .arg(&data_dir)
            .arg("--AvoidDiskWrites")
            .arg("1")
            .arg("--ClientOnly")
            .arg("1")
            .arg("--Log")
            .arg("notice stdout")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let mut child = match cmd.spawn() {
            Ok(child) => child,
            Err(e) => {
                let _ = remove_ghost_session_dir(&base_tmp);
                return Err(format!("Failed to start tor.exe: {}", e));
            }
        };

        let stdout = child.stdout.take();
        let status = Arc::new(Mutex::new(GhostTorStatus {
            active: true,
            ready: false,
            progress: 5,
            socks_port,
            message: "Connecting to Tor (5%)...".to_string(),
            error: None,
        }));
        let emitter: Arc<Mutex<Option<AppHandle>>> = Arc::new(Mutex::new(None));
        let on_ready: Arc<Mutex<Option<ReadyCallback>>> = Arc::new(Mutex::new(None));

        let daemon = Arc::new(Self {
            socks_port,
            data_dir,
            profile_dir,
            session_dir: base_tmp,
            child: Mutex::new(Some(child)),
            cleanup_started: AtomicBool::new(false),
            status: status.clone(),
            emitter: emitter.clone(),
            on_ready: on_ready.clone(),
        });

        if let Some(out) = stdout {
            std::thread::spawn(move || {
                let reader = BufReader::new(out);
                let mut fired_ready = false;
                for line in reader.lines().map_while(Result::ok) {
                    if let Some(idx) = line.find("Bootstrapped ") {
                        let rest = &line[idx + "Bootstrapped ".len()..];
                        let pct: u8 = rest
                            .chars()
                            .take_while(|c| c.is_ascii_digit())
                            .collect::<String>()
                            .parse()
                            .unwrap_or(0);
                        let ready = pct >= 100;
                        let snap = {
                            let mut st = status.lock().unwrap();
                            st.progress = pct.max(st.progress);
                            st.ready = ready || st.ready;
                            st.message = if st.ready {
                                "Connected to Tor network".to_string()
                            } else {
                                format!("Connecting to Tor ({}%)...", st.progress)
                            };
                            st.clone()
                        };
                        if let Some(app) = emitter.lock().unwrap().as_ref().cloned() {
                            let _ = app.emit("ghost-tor-status", &snap);
                            if snap.ready && !fired_ready {
                                fired_ready = true;
                                if let Some(cb) = on_ready.lock().unwrap().as_ref() {
                                    cb(app);
                                }
                            }
                        }
                    }
                }
                // Tor stdout closed -> fail closed if it exited unexpectedly!
                let snap = {
                    let mut st = status.lock().unwrap();
                    if st.active {
                        st.ready = false;
                        st.error = Some("Tor process stopped — Ghost traffic blocked (fail-closed)".to_string());
                        st.message = "Tor disconnected — traffic blocked".to_string();
                    }
                    st.clone()
                };
                if let Some(app) = emitter.lock().unwrap().as_ref() {
                    let _ = app.emit("ghost-tor-status", &snap);
                }
            });
        }

        Ok(daemon)
    }

    pub fn attach_app<F>(&self, app: AppHandle, on_ready_cb: F)
    where
        F: Fn(AppHandle) + Send + Sync + 'static,
    {
        *self.emitter.lock().unwrap() = Some(app.clone());
        *self.on_ready.lock().unwrap() = Some(Box::new(on_ready_cb));
        let snap = self.status.lock().unwrap().clone();
        let _ = app.emit("ghost-tor-status", &snap);
        if snap.ready {
            if let Some(cb) = self.on_ready.lock().unwrap().as_ref() {
                cb(app);
            }
        }
    }

    pub fn is_ready(&self) -> bool {
        let ready_flag = self.status.lock().unwrap().ready;
        if !ready_flag {
            return false;
        }
        let mut guard = self.child.lock().unwrap();
        if let Some(ref mut c) = *guard {
            match c.try_wait() {
                Ok(None) => true, // still running
                _ => {
                    let mut st = self.status.lock().unwrap();
                    st.ready = false;
                    st.error = Some("Tor exited unexpectedly (fail-closed)".to_string());
                    false
                }
            }
        } else {
            false
        }
    }

    pub fn current_status(&self) -> GhostTorStatus {
        self.status.lock().unwrap().clone()
    }

    pub fn shutdown(&self) {
        {
            let mut st = self.status.lock().unwrap();
            st.active = false;
            st.ready = false;
        }
        if let Some(mut child) = self.child.lock().unwrap().take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.cleanup_session_dir();
    }

    fn cleanup_session_dir(&self) {
        if self.cleanup_started.swap(true, Ordering::SeqCst) {
            let _ = try_remove_ghost_session_dir(&self.session_dir);
            return;
        }
        schedule_ghost_session_cleanup(&self.session_dir);
    }
}

impl Drop for GhostTorDaemon {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn ghost_session_suffix(name: &str) -> Option<&str> {
    name.strip_prefix("MoonGhostFailClosed-")
        .or_else(|| name.strip_prefix("MoonGhost-"))
}

fn ghost_session_name_ok(name: &str) -> bool {
    ghost_session_suffix(name)
        .map(|suffix| Uuid::parse_str(suffix).is_ok())
        .unwrap_or(false)
}

fn strip_windows_verbatim_prefix(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{}", rest))
    } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path.to_path_buf()
    }
}

fn paths_equal(a: &Path, b: &Path) -> bool {
    let a = strip_windows_verbatim_prefix(a);
    let b = strip_windows_verbatim_prefix(b);
    #[cfg(windows)]
    {
        a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy())
    }
    #[cfg(not(windows))]
    {
        a == b
    }
}

fn canonicalize_or_raw(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// True when `path` is a direct `MoonGhost-<uuid>` / `MoonGhostFailClosed-<uuid>` child of `temp_root`.
pub fn is_safe_ghost_session_dir_in(path: &Path, temp_root: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if !ghost_session_name_ok(name) {
        return false;
    }
    if path
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        // Allow `..` only if the resolved location is still the session folder itself.
        if let (Ok(canon), Ok(root)) = (std::fs::canonicalize(path), std::fs::canonicalize(temp_root)) {
            return canon
                .parent()
                .map(|parent| paths_equal(parent, &root))
                .unwrap_or(false)
                && canon
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(ghost_session_name_ok)
                    .unwrap_or(false);
        }
        return false;
    }
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        let parent = match path.parent() {
            Some(parent) => canonicalize_or_raw(parent),
            None => return false,
        };
        return paths_equal(&parent, &canonicalize_or_raw(temp_root));
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return false;
    }
    let canon = canonicalize_or_raw(path);
    let root = canonicalize_or_raw(temp_root);
    canon
        .parent()
        .map(|parent| paths_equal(parent, &root))
        .unwrap_or(false)
}

pub fn is_safe_ghost_session_dir(path: &Path) -> bool {
    is_safe_ghost_session_dir_in(path, &std::env::temp_dir())
}

pub fn write_ghost_session_lock(dir: &Path, pid: u32) -> std::io::Result<()> {
    std::fs::write(dir.join(GHOST_LOCK_FILE), pid.to_string())
}

fn read_ghost_session_lock(dir: &Path) -> Option<u32> {
    let raw = std::fs::read_to_string(dir.join(GHOST_LOCK_FILE)).ok()?;
    raw.trim().parse().ok()
}

pub fn try_remove_ghost_session_dir(dir: &Path) -> bool {
    try_remove_ghost_session_dir_in(dir, &std::env::temp_dir())
}

fn try_remove_ghost_session_dir_in(dir: &Path, temp_root: &Path) -> bool {
    if !dir.exists() {
        return true;
    }
    if !is_safe_ghost_session_dir_in(dir, temp_root) {
        return false;
    }
    std::fs::remove_dir_all(dir).is_ok() || !dir.exists()
}

pub fn remove_ghost_session_dir(dir: &Path) -> bool {
    for attempt in 0..10 {
        if try_remove_ghost_session_dir(dir) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(40 * (attempt + 1)));
    }
    try_remove_ghost_session_dir(dir)
}

fn ghost_session_is_live(dir: &Path) -> bool {
    if let Some(pid) = read_ghost_session_lock(dir) {
        return crate::state::pid_is_alive(pid);
    }
    let cutoff = SystemTime::now()
        .checked_sub(GHOST_STALE_AFTER)
        .unwrap_or(UNIX_EPOCH);
    dir.metadata()
        .ok()
        .and_then(|m| m.modified().ok())
        .map(|modified| modified >= cutoff)
        .unwrap_or(true)
}

pub fn sweep_stale_ghost_session_dirs() -> usize {
    sweep_stale_ghost_session_dirs_in(&std::env::temp_dir())
}

pub fn sweep_stale_ghost_session_dirs_in(temp_root: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(temp_root) else {
        return 0;
    };
    let mut removed = 0usize;
    for entry in entries.flatten() {
        let path = entry.path();
        if !is_safe_ghost_session_dir_in(&path, temp_root) {
            continue;
        }
        if ghost_session_is_live(&path) {
            continue;
        }
        if try_remove_ghost_session_dir_in(&path, temp_root) {
            removed += 1;
        }
    }
    removed
}

pub fn prepare_ghost_session_dir(dir: &Path) {
    if !is_safe_ghost_session_dir(dir) {
        return;
    }
    let _ = write_ghost_session_lock(dir, std::process::id());
    spawn_ghost_cleanup_helper(dir, std::process::id());
}

pub fn schedule_ghost_session_cleanup(dir: &Path) {
    if try_remove_ghost_session_dir(dir) {
        return;
    }
    if is_safe_ghost_session_dir(dir) {
        spawn_ghost_cleanup_helper(dir, std::process::id());
    }
}

fn spawn_ghost_cleanup_helper(dir: &Path, pid: u32) {
    if !is_safe_ghost_session_dir(dir) {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let mut cmd = Command::new(exe);
    cmd.arg(GHOST_CLEANUP_FLAG)
        .arg(pid.to_string())
        .arg(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        cmd.creation_flags(
            CREATE_NO_WINDOW
                | CREATE_NEW_PROCESS_GROUP
                | DETACHED_PROCESS
                | CREATE_BREAKAWAY_FROM_JOB,
        );
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    if cmd.spawn().is_err() {
        #[cfg(windows)]
        {
            let mut fallback = Command::new(std::env::current_exe().unwrap_or_default());
            fallback
                .arg(GHOST_CLEANUP_FLAG)
                .arg(pid.to_string())
                .arg(dir)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP | DETACHED_PROCESS);
            let _ = fallback.spawn();
        }
    }
}

fn wait_for_pid_exit(pid: u32) {
    if pid == 0 {
        return;
    }
    while crate::state::pid_is_alive(pid) {
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Hidden helper entry: wait until the Ghost process exits, then delete its temp profile.
/// Returns true when argv requested cleanup and the caller should exit without starting the UI.
pub fn run_ghost_cleanup_helper(argv: &[String]) -> bool {
    let Some(idx) = argv.iter().position(|a| a == GHOST_CLEANUP_FLAG) else {
        return false;
    };
    let pid = argv
        .get(idx + 1)
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0);
    if let Some(path) = argv.get(idx + 2).map(PathBuf::from) {
        if is_safe_ghost_session_dir(&path) {
            wait_for_pid_exit(pid);
            let _ = remove_ghost_session_dir(&path);
        }
    }
    true
}

#[cfg(test)]
mod ghost_cleanup_tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};
    use std::time::{Duration, SystemTime};

    fn isolated_temp_root() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mb_ghost_clean_{}_{}",
            std::process::id(),
            Uuid::new_v4()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_session(root: &std::path::Path, name: &str, pid: Option<u32>) -> PathBuf {
        let dir = root.join(name);
        fs::create_dir_all(dir.join("wv-profile")).unwrap();
        fs::write(dir.join("wv-profile").join("Cookies"), b"ghost").unwrap();
        if let Some(pid) = pid {
            write_ghost_session_lock(&dir, pid).unwrap();
        }
        dir
    }

    fn dead_pid() -> u32 {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .arg("--exact")
            .arg("tor_mgr::ghost_cleanup_tests::dead_pid_helper_never_runs")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn short-lived helper");
        let pid = child.id();
        let _ = child.kill();
        let _ = child.wait();
        pid
    }

    #[test]
    fn dead_pid_helper_never_runs() {}

    #[test]
    fn ghost_session_dir_accepts_uuid_folders_inside_temp() {
        let root = isolated_temp_root();
        let id = Uuid::new_v4();
        let ghost = root.join(format!("MoonGhost-{id}"));
        let fail_closed = root.join(format!("MoonGhostFailClosed-{id}"));
        fs::create_dir_all(&ghost).unwrap();
        fs::create_dir_all(&fail_closed).unwrap();
        assert!(is_safe_ghost_session_dir_in(&ghost, &root));
        assert!(is_safe_ghost_session_dir_in(&fail_closed, &root));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ghost_session_dir_rejects_escape_and_unrelated_paths() {
        let root = isolated_temp_root();
        let id = Uuid::new_v4();
        fs::create_dir_all(root.join(format!("MoonGhost-{id}"))).unwrap();
        fs::create_dir_all(root.join("MoonGhost-not-a-uuid")).unwrap();
        fs::create_dir_all(root.join("other-folder")).unwrap();
        fs::create_dir_all(root.join(format!("MoonGhost-{id}")).join("wv-profile")).unwrap();

        assert!(!is_safe_ghost_session_dir_in(&root, &root));
        assert!(!is_safe_ghost_session_dir_in(&root.join("other-folder"), &root));
        assert!(!is_safe_ghost_session_dir_in(&root.join("MoonGhost-not-a-uuid"), &root));
        assert!(!is_safe_ghost_session_dir_in(
            &root.join(format!("MoonGhost-{id}")).join("wv-profile"),
            &root
        ));
        assert!(!is_safe_ghost_session_dir_in(
            &root.join("..").join(format!("MoonGhost-{id}")),
            &root
        ));
        assert!(!is_safe_ghost_session_dir_in(
            &std::env::temp_dir().join(format!("MoonGhost-{id}")),
            &root
        ));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn stale_ghost_sweep_removes_dead_sessions_and_keeps_live_ones() {
        let root = isolated_temp_root();
        let live = write_session(
            &root,
            &format!("MoonGhost-{}", Uuid::new_v4()),
            Some(std::process::id()),
        );
        let dead = write_session(
            &root,
            &format!("MoonGhost-{}", Uuid::new_v4()),
            Some(dead_pid()),
        );
        let fail_closed = write_session(
            &root,
            &format!("MoonGhostFailClosed-{}", Uuid::new_v4()),
            Some(dead_pid()),
        );
        let unrelated = root.join("keep-me");
        fs::create_dir_all(&unrelated).unwrap();

        let removed = sweep_stale_ghost_session_dirs_in(&root);
        assert!(removed >= 2, "removed {removed}");
        assert!(live.exists(), "active Ghost Window folder must stay");
        assert!(live.join("wv-profile").join("Cookies").exists());
        assert!(!dead.exists());
        assert!(!fail_closed.exists());
        assert!(unrelated.exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn stale_ghost_sweep_keeps_unlocked_recent_folders() {
        let root = isolated_temp_root();
        let recent = write_session(&root, &format!("MoonGhost-{}", Uuid::new_v4()), None);
        let removed = sweep_stale_ghost_session_dirs_in(&root);
        assert_eq!(removed, 0);
        assert!(recent.exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn stale_ghost_sweep_removes_unlocked_old_folders() {
        let root = isolated_temp_root();
        let old = write_session(&root, &format!("MoonGhost-{}", Uuid::new_v4()), None);
        let old_time = SystemTime::now()
            .checked_sub(Duration::from_secs(10 * 60))
            .unwrap();
        filetime_set(&old, old_time);
        let removed = sweep_stale_ghost_session_dirs_in(&root);
        assert_eq!(removed, 1);
        assert!(!old.exists());
        let _ = fs::remove_dir_all(&root);
    }

    fn filetime_set(path: &std::path::Path, time: SystemTime) {
        #[cfg(windows)]
        let file = {
            use std::os::windows::fs::OpenOptionsExt;
            const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
            fs::OpenOptions::new()
                .write(true)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
                .open(path)
                .unwrap()
        };
        #[cfg(not(windows))]
        let file = fs::File::open(path).unwrap();
        file.set_modified(time).unwrap();
    }
}
