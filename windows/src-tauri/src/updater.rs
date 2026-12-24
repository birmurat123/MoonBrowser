//! MoonBrowser self-updater (GitHub Releases).
//!
//! * One check per launch (triggered by the UI a few seconds after it is interactive), never in a
//!   Ghost Window, no background timers.
//! * Strict semver comparison of the release tag against the running version.
//! * Downloads only from the MoonBrowser release download path; every redirect hop is checked
//!   against a host allowlist, HTTPS only, size-capped.
//! * Mandatory SHA-256 verification against `SHA256SUMS.txt` from the same release; on mismatch
//!   or missing entry the file is deleted and nothing is run (fail closed).

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter};

pub const RELEASES_API: &str = "https://api.github.com/repos/birmurat123/MoonBrowser/releases/latest";
pub const RELEASE_PAGE: &str = "https://github.com/birmurat123/MoonBrowser/releases/latest";
const DOWNLOAD_PREFIX: &str = "https://github.com/birmurat123/MoonBrowser/releases/download/";
const REPO_DOWNLOAD_PATH: &str = "/birmurat123/MoonBrowser/releases/download/";
const MAX_DOWNLOAD_BYTES: u64 = 400 * 1024 * 1024;
const MAX_SUMS_BYTES: u64 = 64 * 1024;
const MAX_SIG_BYTES: u64 = 4 * 1024;
const MAX_NOTES_CHARS: usize = 1500;

static CANCEL: AtomicBool = AtomicBool::new(false);
static BUSY: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UpdateInfo {
    /// "up_to_date" | "update_available" | "skipped" | "blocked_in_ghost" | "error"
    pub status: String,
    pub current_version: String,
    pub latest_version: Option<String>,
    /// Plain text only; the UI renders it with textContent.
    pub notes: Option<String>,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub sums_url: Option<String>,
    #[serde(default)]
    pub sums_sig_url: Option<String>,
    pub release_url: String,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetKind {
    WindowsSetup,
    LinuxAppImage,
    LinuxDeb,
}

pub fn current_asset_kind() -> AssetKind {
    if cfg!(target_os = "windows") {
        AssetKind::WindowsSetup
    } else if std::env::var_os("APPIMAGE").is_some() {
        AssetKind::LinuxAppImage
    } else {
        AssetKind::LinuxDeb
    }
}

pub fn expected_asset_name(kind: AssetKind, ver: &str) -> String {
    match kind {
        AssetKind::WindowsSetup => format!("MoonBrowser_{ver}_x64-setup.exe"),
        AssetKind::LinuxAppImage => format!("MoonBrowser-{ver}-x86_64.AppImage"),
        AssetKind::LinuxDeb => format!("moonbrowser_{ver}_amd64.deb"),
    }
}

/// Strict `MAJOR.MINOR.PATCH` (optional leading `v`). Prereleases, build metadata, leading zeros
/// and anything malformed are rejected.
pub fn parse_semver(tag: &str) -> Option<(u64, u64, u64)> {
    let t = tag.trim();
    let t = t.strip_prefix('v').or_else(|| t.strip_prefix('V')).unwrap_or(t);
    let parts: Vec<&str> = t.split('.').collect();
    if parts.len() != 3 {
        return None;
    }
    let mut nums = [0u64; 3];
    for (i, p) in parts.iter().enumerate() {
        if p.is_empty() || p.len() > 9 || !p.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        if p.len() > 1 && p.starts_with('0') {
            return None;
        }
        nums[i] = p.parse().ok()?;
    }
    Some((nums[0], nums[1], nums[2]))
}

pub fn is_newer(latest_tag: &str, current: &str) -> bool {
    match (parse_semver(latest_tag), parse_semver(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

/// The first URL of any update download must be a MoonBrowser release download (HTTPS).
pub fn is_allowed_initial_url(raw: &str) -> bool {
    raw.starts_with(DOWNLOAD_PREFIX)
        && url::Url::parse(raw)
            .map(|u| u.scheme() == "https" && u.host_str() == Some("github.com") && u.port().is_none())
            .unwrap_or(false)
}

/// Every redirect hop: HTTPS only, and only GitHub (same repo download path) or GitHub's
/// release asset CDN.
pub fn is_allowed_redirect(u: &url::Url) -> bool {
    if u.scheme() != "https" || u.port().is_some() || !u.username().is_empty() || u.password().is_some() {
        return false;
    }
    match u.host_str() {
        Some("github.com") => u.path().starts_with(REPO_DOWNLOAD_PATH),
        Some("objects.githubusercontent.com") | Some("release-assets.githubusercontent.com") => true,
        _ => false,
    }
}

/// Find the hash for `filename` in a `sha256sum`-style file (`<hex>  <name>` or `<hex> *<name>`).
/// Other lines are ignored.
pub fn parse_sha256sums(text: &str, filename: &str) -> Option<String> {
    for line in text.lines() {
        let line = line.trim();
        let mut it = line.splitn(2, char::is_whitespace);
        let (Some(hash), Some(rest)) = (it.next(), it.next()) else {
            continue;
        };
        let name = rest.trim_start().trim_start_matches('*');
        if hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()) && name == filename {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

pub fn sha256_file(path: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Verify `path` against `expected` (lowercase hex). On any mismatch the file is deleted.
pub fn verify_or_delete(path: &Path, expected: &str) -> Result<(), String> {
    let ok = sha256_file(path)
        .map(|h| !expected.is_empty() && h.eq_ignore_ascii_case(expected))
        .unwrap_or(false);
    if ok {
        Ok(())
    } else {
        let _ = std::fs::remove_file(path);
        Err("Security check failed: the downloaded file does not match the published SHA-256 checksum. It was deleted and nothing was installed.".to_string())
    }
}

fn http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .https_only(true)
        .user_agent(concat!("MoonBrowser-Updater/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(std::time::Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 6 {
                attempt.error("too many redirects")
            } else if is_allowed_redirect(attempt.url()) {
                attempt.follow()
            } else {
                attempt.error("redirect to a host outside the update allowlist")
            }
        }))
        .build()
        .map_err(|e| e.to_string())
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

fn base_info(status: &str, message: &str) -> UpdateInfo {
    UpdateInfo {
        status: status.to_string(),
        current_version: env!("CARGO_PKG_VERSION").to_string(),
        release_url: RELEASE_PAGE.to_string(),
        message: message.to_string(),
        ..Default::default()
    }
}

/// Plain-text release notes: strip control chars (keep newlines), cap length.
pub fn sanitize_notes(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| *c == '\n' || !c.is_control())
        .take(MAX_NOTES_CHARS)
        .collect();
    cleaned.trim().to_string()
}

/// Pure decision logic (unit-tested): compare a release against the running version.
fn evaluate_release(rel: GhRelease, current: &str, kind: AssetKind, skipped: &str, manual: bool) -> UpdateInfo {
    if rel.draft || rel.prerelease || parse_semver(&rel.tag_name).is_none() || !is_newer(&rel.tag_name, current) {
        return base_info("up_to_date", "You're up to date.");
    }
    let (a, b, c) = parse_semver(&rel.tag_name).unwrap();
    let ver = format!("{a}.{b}.{c}");
    if !manual && parse_semver(skipped).map(|s| s == (a, b, c)).unwrap_or(false) {
        let mut i = base_info("skipped", "This version was skipped.");
        i.latest_version = Some(ver);
        return i;
    }
    let want = expected_asset_name(kind, &ver);
    let find = |n: &str| {
        rel.assets
            .iter()
            .find(|x| x.name == n && is_allowed_initial_url(&x.browser_download_url))
            .map(|x| x.browser_download_url.clone())
    };
    let mut i = base_info("update_available", &format!("MoonBrowser {ver} is available."));
    i.latest_version = Some(ver);
    i.notes = rel.body.as_deref().map(sanitize_notes).filter(|s| !s.is_empty());
    i.asset_url = find(&want);
    i.sums_url = find("SHA256SUMS.txt");
    i.sums_sig_url = find("SHA256SUMS.txt.sig");
    i.asset_name = Some(want);
    i
}

/// One update check. `manual` ignores the skipped version. Never runs in a Ghost Window.
pub async fn check(is_ghost: bool, skipped: &str, manual: bool) -> UpdateInfo {
    if is_ghost {
        return base_info("blocked_in_ghost", "Update checks are disabled in Ghost Window.");
    }
    let fetch = async {
        let client = http_client()?;
        let resp = client
            .get(RELEASES_API)
            .header("Accept", "application/vnd.github+json")
            .timeout(std::time::Duration::from_secs(20))
            .send()
            .await
            .map_err(|_| "network".to_string())?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {}", resp.status().as_u16()));
        }
        let bytes = resp.bytes().await.map_err(|_| "network".to_string())?;
        if bytes.len() > 2 * 1024 * 1024 {
            return Err("response too large".to_string());
        }
        serde_json::from_slice::<GhRelease>(&bytes).map_err(|_| "bad response".to_string())
    };
    match fetch.await {
        Ok(rel) => evaluate_release(rel, env!("CARGO_PKG_VERSION"), current_asset_kind(), skipped, manual),
        Err(_) => base_info(
            "error",
            "Couldn't check for updates right now. Check your connection and try again later.",
        ),
    }
}

#[derive(Clone, Serialize)]
struct Progress {
    received: u64,
    total: u64,
    /// "downloading" | "verifying" | "installing"
    stage: &'static str,
    version: String,
}

async fn fetch_capped(
    client: &reqwest::Client,
    url: &str,
    cap: u64,
    dest: Option<&Path>,
    app: Option<&AppHandle>,
) -> Result<Vec<u8>, String> {
    use std::io::Write;
    if !is_allowed_initial_url(url) {
        return Err("Blocked: update URL is outside the MoonBrowser release allowlist.".to_string());
    }
    let mut resp = client.get(url).send().await.map_err(|e| {
        if e.is_redirect() {
            "Blocked: the download redirected to a host outside the allowlist.".to_string()
        } else {
            "Download failed (network error).".to_string()
        }
    })?;
    if !is_allowed_redirect(resp.url()) || !resp.status().is_success() {
        return Err(format!("Download failed (HTTP {}).", resp.status().as_u16()));
    }
    let total = resp.content_length().unwrap_or(0);
    if total > cap {
        return Err("Download refused: file is larger than the allowed update size.".to_string());
    }
    let mut file = match dest {
        Some(p) => Some(std::fs::File::create(p).map_err(|e| format!("Cannot write update file: {e}"))?),
        None => None,
    };
    let mut mem = Vec::new();
    let mut received: u64 = 0;
    let mut last_emit: u64 = 0;
    while let Some(chunk) = resp.chunk().await.map_err(|_| "Download interrupted.".to_string())? {
        if CANCEL.load(Ordering::SeqCst) {
            return Err("cancelled".to_string());
        }
        received += chunk.len() as u64;
        if received > cap {
            return Err("Download refused: file is larger than the allowed update size.".to_string());
        }
        match file.as_mut() {
            Some(f) => f.write_all(&chunk).map_err(|e| format!("Cannot write update file: {e}"))?,
            None => mem.extend_from_slice(&chunk),
        }
        if let Some(a) = app {
            if received - last_emit >= 256 * 1024 || received == total {
                last_emit = received;
                let _ = a.emit(
                    "update-progress",
                    Progress { received, total, stage: "downloading", version: String::new() },
                );
            }
        }
    }
    if let Some(mut f) = file {
        f.flush().map_err(|e| e.to_string())?;
    }
    Ok(mem)
}

/// Strict MAJOR.MINOR.PATCH with no leading v, no leading zeros and no other characters
/// (safe to embed in a release URL or a temp folder name).
pub fn is_strict_version(v: &str) -> bool {
    if v.is_empty() || v.len() > 32 || v.starts_with(['v', 'V']) {
        return false;
    }
    !v.chars().any(|c| c.is_whitespace()) && parse_semver(v).is_some()
}

/// Official download URL for one release file. The version is validated first, so the URL can
/// only ever point under the MoonBrowser release download path.
pub fn release_file_url(ver: &str, file: &str) -> Result<String, String> {
    if !is_strict_version(ver) {
        return Err("Invalid version.".to_string());
    }
    if file.is_empty() || file.contains(['/', '\\', '?', '#', '%']) || file.contains("..") {
        return Err("Invalid asset name.".to_string());
    }
    Ok(format!("{DOWNLOAD_PREFIX}v{ver}/{file}"))
}

/// Fresh per-update temp folder: <temp>/moonbrowser-update-<ver>-<pid>
pub fn update_temp_dir(ver: &str) -> PathBuf {
    let safe: String = ver.chars().filter(|c| c.is_ascii_digit() || *c == '.').collect();
    std::env::temp_dir().join(format!("moonbrowser-update-{safe}-{}", std::process::id()))
}

fn emit_stage(app: &AppHandle, stage: &'static str, ver: &str) {
    let _ = app.emit(
        "update-progress",
        Progress { received: 0, total: 0, stage, version: ver.to_string() },
    );
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallOutcome {
    /// Installer/relaunch spawned; caller should exit.
    Restarting,
    /// Verified .deb downloaded for manual apt install (never runs sudo silently).
    DebReady { path: String, command: String },
}

/// Where the verified file is written: next to the AppImage (for atomic rename), into Downloads
/// (or temp dir fallback) for .deb, or a fresh per-update temp folder for Windows setup.
fn download_target(kind: AssetKind, name: &str, ver: &str) -> Result<PathBuf, String> {
    match kind {
        AssetKind::LinuxAppImage => {
            let cur = PathBuf::from(std::env::var_os("APPIMAGE").ok_or("APPIMAGE not set")?);
            let dir = cur.parent().ok_or("invalid AppImage path")?;
            Ok(dir.join(format!(".{name}.part")))
        }
        AssetKind::LinuxDeb => {
            let dir = dirs::download_dir().unwrap_or_else(|| update_temp_dir(ver));
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            Ok(dir.join(name))
        }
        AssetKind::WindowsSetup => {
            let dir = update_temp_dir(ver);
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            Ok(dir.join(name))
        }
    }
}

pub fn cancel_download() {
    CANCEL.store(true, Ordering::SeqCst);
}

/// Download the platform asset + SHA256SUMS.txt, verify, return the verified path.
pub async fn download_verified(app: &AppHandle, info: &UpdateInfo, is_ghost: bool) -> Result<PathBuf, String> {
    if is_ghost {
        return Err("Updates are disabled in Ghost Window.".to_string());
    }
    let (Some(name), Some(asset_url)) = (info.asset_name.as_deref(), info.asset_url.as_deref()) else {
        return Err("missing_asset".to_string());
    };
    let ver = info.latest_version.clone().unwrap_or_default();
    let Some(sums_url) = info.sums_url.as_deref() else {
        return Err("Security check failed: this release has no SHA256SUMS.txt, so it cannot be verified.".to_string());
    };
    let Some(sums_sig_url) = info.sums_sig_url.as_deref() else {
        return Err("Security check failed: this release has no SHA256SUMS.txt.sig signature, so it cannot be verified.".to_string());
    };
    if name.contains(['/', '\\']) || name.contains("..") {
        return Err("Invalid asset name.".to_string());
    }
    if BUSY.swap(true, Ordering::SeqCst) {
        return Err("An update download is already running.".to_string());
    }
    CANCEL.store(false, Ordering::SeqCst);
    let res = async {
        emit_stage(app, "verifying", &ver);
        let client = http_client()?;
        let sums = fetch_capped(&client, sums_url, MAX_SUMS_BYTES, None, None).await?;
        let sig = fetch_capped(&client, sums_sig_url, MAX_SIG_BYTES, None, None).await?;
        // Fail closed: the manifest signature is checked BEFORE the installer is downloaded.
        crate::release_sig::verify_manifest_signature(&sums, &sig)?;
        emit_stage(app, "downloading", &ver);
        let expected = parse_sha256sums(&String::from_utf8_lossy(&sums), name).ok_or_else(|| {
            "Security check failed: no checksum for this file in SHA256SUMS.txt. Nothing was installed.".to_string()
        })?;
        let dest = download_target(current_asset_kind(), name, &ver)?;
        if let Err(e) = fetch_capped(&client, asset_url, MAX_DOWNLOAD_BYTES, Some(&dest), Some(app)).await {
            let _ = std::fs::remove_file(&dest);
            return Err(e);
        }
        emit_stage(app, "verifying", &ver);
        verify_or_delete(&dest, &expected)?;
        Ok(dest)
    }
    .await;
    BUSY.store(false, Ordering::SeqCst);
    res
}

/// Install a verified update. For Windows and Linux AppImage, spawns the replacement/installer
/// and returns InstallOutcome::Restarting so the caller exits. For Linux .deb, opens the
/// containing folder and returns InstallOutcome::DebReady with the exact sudo apt install
/// command (never invokes sudo silently).
pub fn install_verified(path: &Path) -> Result<InstallOutcome, String> {
    match current_asset_kind() {
        AssetKind::WindowsSetup => {
            spawn_silent_update_helper(path)?;
            Ok(InstallOutcome::Restarting)
        }
        AssetKind::LinuxAppImage => {
            let cur = PathBuf::from(std::env::var_os("APPIMAGE").ok_or("APPIMAGE not set")?);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
                    .map_err(|e| e.to_string())?;
            }
            std::fs::rename(path, &cur).map_err(|e| format!("Could not replace the AppImage: {e}"))?;
            std::process::Command::new(&cur)
                .spawn()
                .map_err(|e| format!("Updated, but could not restart: {e}"))?;
            Ok(InstallOutcome::Restarting)
        }
        AssetKind::LinuxDeb => {
            if let Some(dir) = path.parent() {
                let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
            }
            let file_name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "moonbrowser.deb".to_string());
            Ok(InstallOutcome::DebReady {
                path: path.to_string_lossy().to_string(),
                command: format!("sudo apt install ./{file_name}"),
            })
        }
    }
}

/// Quote a path for a batch file. Rejects characters that batch parsing cannot carry safely.
#[cfg(any(windows, test))]
fn batch_quote(p: &Path) -> Result<String, String> {
    let s = p.to_string_lossy().trim_start_matches(r"\\?\").to_string();
    if s.contains(['"', '%', '!', '\r', '\n']) {
        return Err("Unsupported character in update path.".to_string());
    }
    Ok(format!("\"{s}\""))
}

/// Registered per-user install folder (HKCU uninstall key), if it still holds moonbrowser.exe.
#[cfg(windows)]
fn registered_install_exe() -> Option<PathBuf> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ,
    };
    let sub = HSTRING::from(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\MoonBrowser");
    let val = HSTRING::from("InstallLocation");
    let mut buf = vec![0u16; 1024];
    let mut len = (buf.len() * 2) as u32;
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(sub.as_ptr()),
            PCWSTR(val.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut len),
        )
    };
    if rc != ERROR_SUCCESS {
        return None;
    }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let dir = String::from_utf16_lossy(&buf[..n]).trim().trim_matches('"').to_string();
    if dir.is_empty() {
        return None;
    }
    let exe = PathBuf::from(dir).join("moonbrowser.exe");
    exe.is_file().then_some(exe)
}

/// Build the detached update helper script.
///
/// The helper logs every step to %TEMP%\moonbrowser-updater.log, waits for the MoonBrowser
/// process (pid) to exit, waits until the installed executable is no longer locked, runs the
/// verified NSIS installer silently (/S /UPDATE), checks its exit code (falling back to the
/// interactive installer when the silent install fails), and finally relaunches MoonBrowser so
/// the browser never stays closed.
#[cfg(any(windows, test))]
#[allow(clippy::too_many_arguments)]
fn build_update_helper_script(
    pid: u32,
    setup: &Path,
    dir: &Path,
    relaunch: &Path,
    current: &Path,
    install_dir: &Path,
) -> Result<String, String> {
    let setup_q = batch_quote(setup)?;
    let relaunch_q = batch_quote(relaunch)?;
    let current_q = batch_quote(current)?;
    let dir_q = batch_quote(dir)?;
    let install_q = batch_quote(install_dir)?;
    let lines = [
        "@echo off".to_string(),
        "setlocal EnableExtensions DisableDelayedExpansion".to_string(),
        "set \"LOG=%TEMP%\\moonbrowser-updater.log\"".to_string(),
        format!("call :log \"helper started (waiting for MoonBrowser PID {pid})\""),
        "rem Wait (max ~90 s) for MoonBrowser to exit.".to_string(),
        "set /a TRIES=0".to_string(),
        ":mb_wait".to_string(),
        format!("tasklist /FI \"PID eq {pid}\" /NH 2>nul | find \"{pid}\" >nul || goto mb_gone"),
        "set /a TRIES+=1".to_string(),
        "if %TRIES% GEQ 180 goto mb_gone".to_string(),
        "ping -n 1 -w 500 127.0.0.1 >nul".to_string(),
        "goto mb_wait".to_string(),
        ":mb_gone".to_string(),
        "rem Wait (max ~30 s) until the installed executable is no longer locked.".to_string(),
        "set /a TRIES=0".to_string(),
        ":mb_unlock".to_string(),
        format!("if not exist {relaunch_q} goto mb_unlocked"),
        format!(">>{relaunch_q} rem 2>nul && goto mb_unlocked"),
        "set /a TRIES+=1".to_string(),
        "if %TRIES% GEQ 60 goto mb_unlocked".to_string(),
        "ping -n 1 -w 500 127.0.0.1 >nul".to_string(),
        "goto mb_unlock".to_string(),
        ":mb_unlocked".to_string(),
        "rem Silent in-place update: no wizard pages, no prompts.".to_string(),
        format!("call :log \"running silent installer: {setup_q}\""),
        format!("start \"\" /wait {setup_q} /S /UPDATE"),
        "set \"RC=%ERRORLEVEL%\"".to_string(),
        "call :log \"silent installer exit code %RC%\"".to_string(),
        "if \"%RC%\"==\"0\" goto mb_installed".to_string(),
        "rem Silent install failed: show the interactive installer instead of silently vanishing.".to_string(),
        "call :log \"silent install failed, starting interactive installer\"".to_string(),
        format!("start \"\" /wait {setup_q}"),
        "call :log \"interactive installer exit code %ERRORLEVEL%\"".to_string(),
        ":mb_installed".to_string(),
        "rem Give the installer a moment to release files, then relaunch.".to_string(),
        "ping -n 2 127.0.0.1 >nul".to_string(),
        format!("if exist {relaunch_q} goto mb_relaunch_installed"),
        format!("if exist {current_q} goto mb_relaunch_current"),
        format!("call :log \"nothing to relaunch in {install_q}\""),
        "goto mb_cleanup".to_string(),
        ":mb_relaunch_installed".to_string(),
        format!("call :log \"relaunching {relaunch_q}\""),
        format!("start \"\" /D {install_q} {relaunch_q}"),
        "goto mb_cleanup".to_string(),
        ":mb_relaunch_current".to_string(),
        format!("call :log \"relaunching {current_q}\""),
        format!("start \"\" {current_q}"),
        ":mb_cleanup".to_string(),
        "cd /d \"%TEMP%\"".to_string(),
        format!("rmdir /s /q {dir_q}"),
        "call :log \"helper finished\"".to_string(),
        "exit /b 0".to_string(),
        "".to_string(),
        ":log".to_string(),
        ">>\"%LOG%\" echo [%DATE% %TIME%] %~1".to_string(),
        "exit /b 0".to_string(),
        "".to_string(),
    ];
    Ok(lines.join("\r\n"))
}

/// Windows: write the helper script and start it so that it survives MoonBrowser exiting.
///
/// MoonBrowser (like most GUI apps started from the shell) can run inside a Windows job object
/// that terminates all child processes when the browser exits. A helper started as a normal
/// child is therefore killed together with the browser before it can run the installer.
/// The helper is started through the WMI provider service, which creates it outside this
/// process tree and job. If WMI is unavailable, it is started directly with breakaway flags.
#[cfg(windows)]
fn spawn_silent_update_helper(setup: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;

    let setup = setup.canonicalize().unwrap_or_else(|_| setup.to_path_buf());
    let dir = setup.parent().ok_or("Invalid update folder.")?.to_path_buf();
    let current = std::env::current_exe().map_err(|e| e.to_string())?;
    // Relaunch the registered install, else the per-user default folder, else the running exe.
    let installed = registered_install_exe()
        .or_else(|| {
            dirs::data_local_dir()
                .map(|d| d.join("MoonBrowser").join("moonbrowser.exe"))
                .filter(|p| p.is_file())
        })
        .unwrap_or_else(|| current.clone());
    let install_dir = installed.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| dir.clone());
    let script = build_update_helper_script(
        std::process::id(),
        &setup,
        &dir,
        &installed,
        &current,
        &install_dir,
    )?;
    let script_path = dir.join("apply-update.cmd");
    std::fs::write(&script_path, script).map_err(|e| format!("Could not prepare the update: {e}"))?;
    let script_s = script_path.to_string_lossy().trim_start_matches(r"\\?\").to_string();
    if script_s.contains(['"', '\'']) {
        return Err("Unsupported character in update path.".to_string());
    }

    // 1) Preferred: WMI creates the helper outside this process's job and tree.
    let ps = format!(
        "$ErrorActionPreference='SilentlyContinue';\
         $si = New-CimInstance -ClassName Win32_ProcessStartup -ClientOnly -Property @{{ShowWindow=[uint16]0}};\
         $r = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{{CommandLine='cmd.exe /D /C \"\"{script_s}\"\"'; ProcessStartupInformation=$si}};\
         if ($r -and $r.ReturnValue -eq 0) {{ exit 0 }} else {{ exit 1 }}"
    );
    let wmi_ok = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &ps])
        .current_dir(std::env::temp_dir())
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if wmi_ok {
        return Ok(());
    }

    // 2) Fallback: direct child that asks to break away from any job object.
    let direct = |flags: u32| {
        std::process::Command::new("cmd.exe")
            .arg("/D")
            .arg("/C")
            .arg(&script_path)
            .current_dir(std::env::temp_dir())
            .creation_flags(flags)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
    };
    if direct(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP | CREATE_BREAKAWAY_FROM_JOB).is_ok() {
        return Ok(());
    }
    direct(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP)
        .map(|_| ())
        .map_err(|e| format!("Could not start the silent update: {e}"))
}


#[cfg(not(windows))]
fn spawn_silent_update_helper(_setup: &Path) -> Result<(), String> {
    Err("Silent install is only available on Windows.".to_string())
}

/// Live verification helper: download the manifest + signature of release ver from the official
/// GitHub release, verify the Ed25519 signature, then download the Windows installer into a fresh
/// temp folder and check its SHA-256. Never runs anything. Returns the verified installer path.
pub async fn download_and_verify_version(ver: &str) -> Result<PathBuf, String> {
    let sums_url = release_file_url(ver, "SHA256SUMS.txt")?;
    let sig_url = release_file_url(ver, "SHA256SUMS.txt.sig")?;
    let name = expected_asset_name(AssetKind::WindowsSetup, ver);
    let asset_url = release_file_url(ver, &name)?;
    let client = http_client()?;
    let sums = fetch_capped(&client, &sums_url, MAX_SUMS_BYTES, None, None).await?;
    let sig = fetch_capped(&client, &sig_url, MAX_SIG_BYTES, None, None).await?;
    crate::release_sig::verify_manifest_signature(&sums, &sig)?;
    let expected = parse_sha256sums(&String::from_utf8_lossy(&sums), &name)
        .ok_or_else(|| "Security check failed: no checksum for this file in SHA256SUMS.txt.".to_string())?;
    let dest = download_target(AssetKind::WindowsSetup, &name, ver)?;
    if let Err(e) = fetch_capped(&client, &asset_url, MAX_DOWNLOAD_BYTES, Some(&dest), None).await {
        let _ = std::fs::remove_file(&dest);
        return Err(e);
    }
    verify_or_delete(&dest, &expected)?;
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rel(tag: &str, draft: bool, pre: bool, assets: &[&str]) -> GhRelease {
        GhRelease {
            tag_name: tag.into(),
            draft,
            prerelease: pre,
            body: Some("Fixes <b>stuff</b>\u{0007}".into()),
            assets: assets
                .iter()
                .map(|n| GhAsset {
                    name: n.to_string(),
                    browser_download_url: format!("{DOWNLOAD_PREFIX}v1.2.0/{n}"),
                })
                .collect(),
        }
    }

    #[test]
    fn linux_asset_names_and_manifest_parsing() {
        assert_eq!(
            expected_asset_name(AssetKind::LinuxAppImage, "1.1.27"),
            "MoonBrowser-1.1.27-x86_64.AppImage"
        );
        assert_eq!(
            expected_asset_name(AssetKind::LinuxDeb, "1.1.27"),
            "moonbrowser_1.1.27_amd64.deb"
        );
        let a_hash = "a".repeat(64);
        let d_hash = "b".repeat(64);
        let manifest = format!(
            "{a_hash}  MoonBrowser-1.1.27-x86_64.AppImage\n{d_hash}  moonbrowser_1.1.27_amd64.deb\n"
        );
        assert_eq!(
            parse_sha256sums(&manifest, "MoonBrowser-1.1.27-x86_64.AppImage").as_deref(),
            Some(a_hash.as_str())
        );
        assert_eq!(
            parse_sha256sums(&manifest, "moonbrowser_1.1.27_amd64.deb").as_deref(),
            Some(d_hash.as_str())
        );
        let assets = [
            "MoonBrowser-1.1.27-x86_64.AppImage",
            "moonbrowser_1.1.27_amd64.deb",
            "SHA256SUMS.txt",
            "SHA256SUMS.txt.sig",
        ];
        let appimage_info = evaluate_release(
            rel("v1.1.27", false, false, &assets),
            "1.1.26",
            AssetKind::LinuxAppImage,
            "",
            true,
        );
        assert_eq!(appimage_info.status, "update_available");
        assert_eq!(
            appimage_info.asset_name.as_deref(),
            Some("MoonBrowser-1.1.27-x86_64.AppImage")
        );
        let deb_info = evaluate_release(
            rel("v1.1.27", false, false, &assets),
            "1.1.26",
            AssetKind::LinuxDeb,
            "",
            true,
        );
        assert_eq!(deb_info.status, "update_available");
        assert_eq!(
            deb_info.asset_name.as_deref(),
            Some("moonbrowser_1.1.27_amd64.deb")
        );
    }

    #[test]
    fn semver_parsing_is_strict() {
        assert_eq!(parse_semver("v1.1.23"), Some((1, 1, 23)));
        assert_eq!(parse_semver("1.1.23"), Some((1, 1, 23)));
        for bad in ["1.1", "1.1.23-beta", "1.1.23+b1", "v01.1.1", "1.x.3", "", "v", "1.1.23.4", " 1. 1.2"] {
            assert_eq!(parse_semver(bad), None, "{bad}");
        }
        assert!(is_newer("v1.1.24", "1.1.23"));
        assert!(is_newer("v1.10.0", "1.9.9"));
        assert!(!is_newer("v1.1.23", "1.1.23"));
        assert!(!is_newer("v1.1.22", "1.1.23"));
        assert!(!is_newer("garbage", "1.1.23"));
    }

    #[test]
    fn release_evaluation_ignores_drafts_prereleases_and_honors_skip() {
        let k = AssetKind::WindowsSetup;
        let a = ["MoonBrowser_1.2.0_x64-setup.exe", "SHA256SUMS.txt", "SHA256SUMS.txt.sig"];
        assert_eq!(evaluate_release(rel("v1.2.0", true, false, &a), "1.1.23", k, "", false).status, "up_to_date");
        assert_eq!(evaluate_release(rel("v1.2.0", false, true, &a), "1.1.23", k, "", false).status, "up_to_date");
        assert_eq!(evaluate_release(rel("v1.2.0-rc1", false, false, &a), "1.1.23", k, "", false).status, "up_to_date");
        assert_eq!(evaluate_release(rel("v1.1.23", false, false, &a), "1.1.23", k, "", false).status, "up_to_date");
        // Skip this version: auto check stays quiet, manual check still offers it, newer version prompts again
        assert_eq!(evaluate_release(rel("v1.2.0", false, false, &a), "1.1.23", k, "1.2.0", false).status, "skipped");
        assert_eq!(evaluate_release(rel("v1.2.0", false, false, &a), "1.1.23", k, "1.2.0", true).status, "update_available");
        let i = evaluate_release(rel("v1.2.0", false, false, &a), "1.1.23", k, "1.1.99", false);
        assert_eq!(i.status, "update_available");
        assert_eq!(i.asset_name.as_deref(), Some("MoonBrowser_1.2.0_x64-setup.exe"));
        assert!(i.asset_url.is_some() && i.sums_url.is_some() && i.sums_sig_url.is_some());
        assert_eq!(i.notes.as_deref(), Some("Fixes <b>stuff</b>"));
        // Missing platform asset -> no asset_url (UI offers the release page)
        let m = evaluate_release(rel("v1.2.0", false, false, &["SHA256SUMS.txt"]), "1.1.23", k, "", false);
        assert!(m.asset_url.is_none());
    }

    #[test]
    fn asset_names_per_platform() {
        assert_eq!(expected_asset_name(AssetKind::WindowsSetup, "1.1.23"), "MoonBrowser_1.1.23_x64-setup.exe");
        assert_eq!(expected_asset_name(AssetKind::LinuxAppImage, "1.1.23"), "MoonBrowser-1.1.23-x86_64.AppImage");
        assert_eq!(expected_asset_name(AssetKind::LinuxDeb, "1.1.23"), "moonbrowser_1.1.23_amd64.deb");
    }

    #[test]
    fn url_allowlist_and_redirect_checks() {
        assert!(is_allowed_initial_url("https://github.com/birmurat123/MoonBrowser/releases/download/v1.1.23/a.exe"));
        for bad in [
            "http://github.com/birmurat123/MoonBrowser/releases/download/v1/a.exe",
            "https://github.com/evil/MoonBrowser/releases/download/v1/a.exe",
            "https://github.com.evil.com/birmurat123/MoonBrowser/releases/download/v1/a.exe",
            "https://github.com:8443/birmurat123/MoonBrowser/releases/download/v1/a.exe",
            "https://evil.com/birmurat123/MoonBrowser/releases/download/v1/a.exe",
        ] {
            assert!(!is_allowed_initial_url(bad), "{bad}");
        }
        let ok = |s: &str| is_allowed_redirect(&url::Url::parse(s).unwrap());
        assert!(ok("https://objects.githubusercontent.com/github-production-release-asset/x"));
        assert!(ok("https://release-assets.githubusercontent.com/github-production-release-asset/x"));
        assert!(ok("https://github.com/birmurat123/MoonBrowser/releases/download/v1/a.exe"));
        assert!(!ok("http://objects.githubusercontent.com/x"));
        assert!(!ok("https://github.com/other/repo/releases/download/v1/a.exe"));
        assert!(!ok("https://evil.githubusercontent.com.attacker.net/x"));
        assert!(!ok("https://raw.githubusercontent.com/x"));
        assert!(!ok("https://user:pw@objects.githubusercontent.com/x"));
    }

    #[test]
    fn sha256sums_parsing_and_fail_closed_verification() {
        let sums = "FILE a bytes=1\n12dcf680fd267c64814dd5e3da5f400033d09fe383ee4c07782d43162b2b4edb  MoonBrowser_1.1.22_x64-setup.exe\nABCDEF0123456789abcdef0123456789abcdef0123456789abcdef0123456789 *b.deb\n";
        assert_eq!(
            parse_sha256sums(sums, "MoonBrowser_1.1.22_x64-setup.exe").as_deref(),
            Some("12dcf680fd267c64814dd5e3da5f400033d09fe383ee4c07782d43162b2b4edb")
        );
        assert!(parse_sha256sums(sums, "b.deb").is_some());
        assert!(parse_sha256sums(sums, "missing.exe").is_none());
        assert!(parse_sha256sums(sums, "a").is_none());

        let dir = std::env::temp_dir().join(format!("mb_upd_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("x.bin");
        std::fs::write(&f, b"abc").unwrap();
        let good = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(verify_or_delete(&f, good).is_ok());
        assert!(f.exists());
        assert!(verify_or_delete(&f, &"0".repeat(64)).is_err());
        assert!(!f.exists(), "mismatched file must be deleted");
        std::fs::write(&f, b"abc").unwrap();
        assert!(verify_or_delete(&f, "").is_err());
        assert!(!f.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn ghost_window_never_checks() {
        let i = check(true, "", true).await;
        assert_eq!(i.status, "blocked_in_ghost");
    }

    #[test]
    fn strict_version_validation() {
        for ok in ["1.1.26", "0.0.1", "10.20.30"] {
            assert!(is_strict_version(ok), "{ok}");
            assert!(release_file_url(ok, "SHA256SUMS.txt").unwrap().starts_with(DOWNLOAD_PREFIX));
        }
        for bad in [
            "../1.1.26", "1.1.26/..", "v1.1.26", "1.1", "1.1.26 ", " 1.1.26", "1.1.26-beta",
            "https://evil.example/1.1.26", "1.1.26?x=1", "1..26", "01.1.26", "", "1.1.26\n",
        ] {
            assert!(!is_strict_version(bad), "{bad:?}");
            assert!(release_file_url(bad, "SHA256SUMS.txt").is_err(), "{bad:?}");
        }
        assert!(release_file_url("1.1.26", "../x").is_err());
        assert!(release_file_url("1.1.26", "a/b").is_err());
        assert_eq!(
            release_file_url("1.1.26", "MoonBrowser_1.1.26_x64-setup.exe").unwrap(),
            "https://github.com/birmurat123/MoonBrowser/releases/download/v1.1.26/MoonBrowser_1.1.26_x64-setup.exe"
        );
    }

    // Real published v1.1.26 release manifest and its Ed25519 signature (base64, 89 bytes).
    const V1126_SUMS_B64: &str = "NzNiYzIwZDU4MWE3MWRhNDQyMjcwMjgwNjRmZTM1MjFjYWZkNmFjNzk2NmI3ZTczZTA3MDMxMWQzZmViN2Y5MiAgTW9vbkJyb3dzZXJfMS4xLjI2X3g2NC1zZXR1cC5leGUKMGNhYmViOTgyMzUyZWZhNGQwMzVkMjI5ODJkZWNjOWI1MGRmYjVkZWIxOTI0YjU1MmJmNTQ0MDNmODllZjJiNyAgbW9vbmJyb3dzZXJfMS4xLjI2X2FtZDY0LmRlYgo3NmUzN2JmZDIxZDI4ZWNlMGRhNzQ1MWNjOTQwYjRiNTU3YmI2OWI5NTExZGYxZjJhYTQwN2FjODBhZDE1OWM3ICBNb29uQnJvd3Nlci0xLjEuMjYteDg2XzY0LkFwcEltYWdlCmI0ZTM0ZGIxZDFmYzkyODk3YjQ5YWFjYTA3MTQ4MjI0NDkwYzExNDM2Yzc1YTM3MGYzZWJmN2YwMzc5OGQ5OWUgIE1vb25Ccm93c2VyLTEuMS4yNi1hbmRyb2lkLmFwawo=";
    const V1126_SIG_B64: &str = "MHY0N1pXME1QNFRLd2lYQktWdTA5RGpOVFBZVmNiZVV3Y1dzK2dEdkdQa1E4T2hUeHVVQldTZGtiSnMrSVlKV0JLdTVJV2FTNDRHNFV5VjViM2FuQUE9PQo=";

    fn b64(s: &str) -> Vec<u8> {
        use base64::Engine as _;
        base64::engine::general_purpose::STANDARD.decode(s).unwrap()
    }

    #[test]
    fn real_v1126_manifest_signature_verifies_with_embedded_key() {
        let sums = b64(V1126_SUMS_B64);
        let sig_file = b64(V1126_SIG_B64);
        assert_eq!(sig_file.len(), 89);
        // Base64 text form (as published)
        crate::release_sig::verify_manifest_signature(&sums, &sig_file).expect("published base64 signature");
        // Raw 64-byte form
        let raw = b64(std::str::from_utf8(&sig_file).unwrap().trim());
        assert_eq!(raw.len(), 64);
        crate::release_sig::verify_manifest_signature(&sums, &raw).expect("raw signature");
        // Embedded key fingerprint matches the documented release key.
        assert_eq!(
            crate::release_sig::RELEASE_PUBLIC_KEY_SHA256,
            "bbb4af0b2ca8d3403f78407a9b20294c5fd64bf9c020f29fa0cc5ff984976e99"
        );
    }

    #[test]
    fn real_v1126_tampered_manifest_or_signature_fails_closed() {
        let sums = b64(V1126_SUMS_B64);
        let sig_file = b64(V1126_SIG_B64);
        let mut bad_sums = sums.clone();
        bad_sums[0] = if bad_sums[0] == b'0' { b'1' } else { b'0' };
        assert!(crate::release_sig::verify_manifest_signature(&bad_sums, &sig_file).is_err());
        let mut bad_sig = sig_file.clone();
        bad_sig[5] = if bad_sig[5] == b'A' { b'B' } else { b'A' };
        assert!(crate::release_sig::verify_manifest_signature(&sums, &bad_sig).is_err());
        let mut raw = b64(std::str::from_utf8(&sig_file).unwrap().trim());
        raw[10] ^= 0x01;
        assert!(crate::release_sig::verify_manifest_signature(&sums, &raw).is_err());
        assert!(crate::release_sig::verify_manifest_signature(&sums, b"").is_err());
    }

    #[test]
    fn real_v1126_manifest_hash_lookup_and_mismatch_rejected() {
        let sums = String::from_utf8(b64(V1126_SUMS_B64)).unwrap();
        let win = parse_sha256sums(&sums, "MoonBrowser_1.1.26_x64-setup.exe").expect("windows hash");
        assert_eq!(win, "73bc20d581a71da44227028064fe3521cafd6ac7966b7e73e070311d3feb7f92");
        assert!(parse_sha256sums(&sums, "MoonBrowser_1.1.27_x64-setup.exe").is_none());
        let dir = std::env::temp_dir().join(format!("mb_upd_mismatch_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("MoonBrowser_1.1.26_x64-setup.exe");
        std::fs::write(&f, b"not the real installer").unwrap();
        assert!(verify_or_delete(&f, &win).is_err());
        assert!(!f.exists(), "mismatched download must be deleted");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Live end-to-end check against the real GitHub release (network). Run with:
    /// cargo test --release live_release -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_release_v1126_downloads_and_verifies() {
        let path = download_and_verify_version("1.1.26").await.expect("live verify");
        let hash = sha256_file(&path).unwrap();
        println!("LIVE_VERIFIED {} sha256={hash}", path.file_name().unwrap().to_string_lossy());
        assert_eq!(hash, "73bc20d581a71da44227028064fe3521cafd6ac7966b7e73e070311d3feb7f92");
        assert!(download_and_verify_version("../1.1.26").await.is_err());
        if let Some(d) = path.parent() {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    #[test]
    fn update_helper_script_waits_installs_checks_and_relaunches() {
        let dir = Path::new(r"C:\Temp Dir\moonbrowser-update-1.1.30-42");
        let setup = Path::new(r"C:\Temp Dir\moonbrowser-update-1.1.30-42\MoonBrowser_1.1.30_x64-setup.exe");
        let install = Path::new(r"C:\Test User\AppData\Local\MoonBrowser");
        let exe = Path::new(r"C:\Test User\AppData\Local\MoonBrowser\moonbrowser.exe");
        let s = build_update_helper_script(4242, setup, dir, exe, exe, install).unwrap();
        // Waits for the exact parent PID, with a bounded loop (no goto out of a block).
        assert!(s.contains(r#"tasklist /FI "PID eq 4242" /NH 2>nul | find "4242" >nul || goto mb_gone"#));
        assert!(s.contains("if %TRIES% GEQ 180 goto mb_gone"));
        // Silent install with exit-code check and interactive fallback.
        assert!(s.contains(r#"start "" /wait "C:\Temp Dir\moonbrowser-update-1.1.30-42\MoonBrowser_1.1.30_x64-setup.exe" /S /UPDATE"#));
        assert!(s.contains(r#"set "RC=%ERRORLEVEL%""#));
        assert!(s.contains(r#"if "%RC%"=="0" goto mb_installed"#));
        assert!(s.lines().any(|l| l == r#"start "" /wait "C:\Temp Dir\moonbrowser-update-1.1.30-42\MoonBrowser_1.1.30_x64-setup.exe""#), "interactive fallback line missing");
        // Explicit relaunch of the installed exe, and diagnostics log.
        assert!(s.contains(r#"start "" /D "C:\Test User\AppData\Local\MoonBrowser" "C:\Test User\AppData\Local\MoonBrowser\moonbrowser.exe""#));
        assert!(s.contains(r#"set "LOG=%TEMP%\moonbrowser-updater.log""#));
        // Order: wait -> silent install -> check -> relaunch -> cleanup.
        let pos = |needle: &str| s.find(needle).unwrap_or_else(|| panic!("missing {needle}"));
        assert!(pos(":mb_wait") < pos("/S /UPDATE"));
        assert!(pos("/S /UPDATE") < pos(r#"if "%RC%"=="0""#));
        assert!(pos(r#"if "%RC%"=="0""#) < pos(":mb_relaunch_installed"));
        assert!(pos(":mb_relaunch_installed") < pos("rmdir /s /q"));
        // Every label jumped to exists, and CRLF line endings are used.
        for label in ["mb_gone", "mb_unlocked", "mb_installed", "mb_relaunch_installed", "mb_relaunch_current", "mb_cleanup", "log"] {
            assert!(s.contains(&format!("\r\n:{label}\r\n")), "label {label}");
        }
        assert!(!s.replace("\r\n", "").contains('\n'));
    }

    #[test]
    fn update_helper_script_falls_back_to_running_exe_and_rejects_bad_chars() {
        let dir = Path::new(r"C:\Temp\upd");
        let setup = dir.join("setup.exe");
        let missing = Path::new(r"D:\Apps\Moon Browser\moonbrowser.exe");
        let current = Path::new(r"D:\Portable Moon\moonbrowser.exe");
        let s = build_update_helper_script(7, &setup, dir, missing, current, Path::new(r"D:\Apps\Moon Browser")).unwrap();
        assert!(s.contains(r#"start "" "D:\Portable Moon\moonbrowser.exe""#));
        assert!(s.contains(r#"if exist "D:\Apps\Moon Browser\moonbrowser.exe" goto mb_relaunch_installed"#));
        let bad = dir.join("bad%name.exe");
        assert!(build_update_helper_script(1, &bad, dir, missing, current, dir).is_err());
        let bang = Path::new(r"C:\a!b");
        assert!(build_update_helper_script(1, &setup, bang, missing, current, dir).is_err());
        // Verbatim prefix from canonicalize is stripped.
        let verb = Path::new(r"\\?\C:\Temp\upd\setup.exe");
        let s2 = build_update_helper_script(1, verb, dir, missing, current, dir).unwrap();
        assert!(s2.contains(r#""C:\Temp\upd\setup.exe" /S /UPDATE"#));
        assert!(!s2.contains(r"\\?\"));
    }


}
