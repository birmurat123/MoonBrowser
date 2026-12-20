use serde::Serialize;
use std::io::{BufRead, BufReader};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter};
use uuid::Uuid;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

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
    child: Mutex<Option<Child>>,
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

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Failed to start tor.exe: {}", e))?;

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
            child: Mutex::new(Some(child)),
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
        if let Some(parent) = self.data_dir.parent() {
            let _ = std::fs::remove_dir_all(parent);
        } else {
            let _ = std::fs::remove_dir_all(&self.data_dir);
            let _ = std::fs::remove_dir_all(&self.profile_dir);
        }
    }
}

impl Drop for GhostTorDaemon {
    fn drop(&mut self) {
        self.shutdown();
    }
}
