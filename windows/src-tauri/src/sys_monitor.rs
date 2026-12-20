use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::Instant;

#[derive(Debug, Clone, Serialize)]
pub struct ProcessTreeStats {
    pub process_count: usize,
    pub private_ram_mb: f64,
    pub working_set_mb: f64,
    pub cpu_percent: f64,
}

struct CpuSample {
    at: Instant,
    total_cpu_100ns: u64,
}

static LAST_CPU: once_cell::sync::Lazy<Mutex<Option<CpuSample>>> =
    once_cell::sync::Lazy::new(|| Mutex::new(None));

#[cfg(windows)]
pub fn sample_moonbrowser_stats() -> ProcessTreeStats {
    use windows::Win32::Foundation::{CloseHandle, FILETIME};
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
    use windows::Win32::System::Threading::{
        GetCurrentProcessId, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    let root_pid = unsafe { GetCurrentProcessId() };
    let mut parent_map: HashMap<u32, Vec<u32>> = HashMap::new();

    unsafe {
        if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut pe = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snap, &mut pe).is_ok() {
                loop {
                    parent_map
                        .entry(pe.th32ParentProcessID)
                        .or_default()
                        .push(pe.th32ProcessID);
                    if Process32NextW(snap, &mut pe).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }
    }

    // BFS from root_pid to find entire MoonBrowser + WebView2 process tree
    let mut tree: HashSet<u32> = HashSet::new();
    let mut queue = vec![root_pid];
    tree.insert(root_pid);
    while let Some(pid) = queue.pop() {
        if let Some(children) = parent_map.get(&pid) {
            for &child in children {
                if tree.insert(child) {
                    queue.push(child);
                }
            }
        }
    }

    let mut priv_bytes: u64 = 0;
    let mut ws_bytes: u64 = 0;
    let mut total_cpu_100ns: u64 = 0;

    fn ft_to_u64(ft: FILETIME) -> u64 {
        ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
    }

    for &pid in &tree {
        unsafe {
            if let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                let mut pmc = PROCESS_MEMORY_COUNTERS_EX {
                    cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
                    ..Default::default()
                };
                if GetProcessMemoryInfo(
                    handle,
                    (&mut pmc as *mut PROCESS_MEMORY_COUNTERS_EX).cast(),
                    std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
                )
                .is_ok()
                {
                    priv_bytes = priv_bytes.saturating_add(pmc.PrivateUsage as u64);
                    ws_bytes = ws_bytes.saturating_add(pmc.WorkingSetSize as u64);
                }

                let mut create_ft = FILETIME::default();
                let mut exit_ft = FILETIME::default();
                let mut kernel_ft = FILETIME::default();
                let mut user_ft = FILETIME::default();
                if GetProcessTimes(
                    handle,
                    &mut create_ft,
                    &mut exit_ft,
                    &mut kernel_ft,
                    &mut user_ft,
                )
                .is_ok()
                {
                    total_cpu_100ns = total_cpu_100ns
                        .saturating_add(ft_to_u64(kernel_ft))
                        .saturating_add(ft_to_u64(user_ft));
                }
                let _ = CloseHandle(handle);
            }
        }
    }

    let now = Instant::now();
    let logical_cpus = std::thread::available_parallelism()
        .map(|n| n.get() as f64)
        .unwrap_or(1.0);
    let mut cpu_percent = 0.0;
    if let Ok(mut guard) = LAST_CPU.lock() {
        if let Some(prev) = guard.as_ref() {
            let dt_secs = now.duration_since(prev.at).as_secs_f64();
            if dt_secs > 0.15 && total_cpu_100ns >= prev.total_cpu_100ns {
                let cpu_secs = (total_cpu_100ns - prev.total_cpu_100ns) as f64 / 10_000_000.0;
                cpu_percent = ((cpu_secs / (dt_secs * logical_cpus)) * 100.0).clamp(0.0, 100.0);
            }
        }
        *guard = Some(CpuSample {
            at: now,
            total_cpu_100ns,
        });
    }

    ProcessTreeStats {
        process_count: tree.len(),
        private_ram_mb: (priv_bytes as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0,
        working_set_mb: (ws_bytes as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0,
        cpu_percent: (cpu_percent * 10.0).round() / 10.0,
    }
}

#[cfg(target_os = "linux")]
pub fn sample_moonbrowser_stats() -> ProcessTreeStats {
    let root_pid = std::process::id();
    let mut parent_map: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut stat_cache: HashMap<u32, (u64, u64)> = HashMap::new(); // pid -> (rss_pages, cpu_ticks)

    if let Ok(entries) = std::fs::read_dir("/proc") {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(pid_str) = name.to_str() else { continue };
            let Ok(pid) = pid_str.parse::<u32>() else { continue };
            let stat_path = entry.path().join("stat");
            if let Ok(content) = std::fs::read_to_string(&stat_path) {
                if let Some(rparen) = content.rfind(')') {
                    let fields: Vec<&str> = content[rparen + 1..].split_whitespace().collect();
                    // fields[0]=state, [1]=ppid, [11]=utime, [12]=stime, [21]=rss
                    if fields.len() > 21 {
                        let ppid = fields[1].parse::<u32>().unwrap_or(0);
                        let utime = fields[11].parse::<u64>().unwrap_or(0);
                        let stime = fields[12].parse::<u64>().unwrap_or(0);
                        let rss = fields[21].parse::<u64>().unwrap_or(0);
                        parent_map.entry(ppid).or_default().push(pid);
                        stat_cache.insert(pid, (rss, utime.saturating_add(stime)));
                    }
                }
            }
        }
    }

    let mut tree: HashSet<u32> = HashSet::new();
    let mut queue = vec![root_pid];
    tree.insert(root_pid);
    while let Some(pid) = queue.pop() {
        if let Some(children) = parent_map.get(&pid) {
            for &child in children {
                if tree.insert(child) {
                    queue.push(child);
                }
            }
        }
    }

    let page_size: u64 = 4096;
    let mut rss_bytes: u64 = 0;
    let mut total_ticks: u64 = 0;
    for &pid in &tree {
        if let Some(&(rss_pages, ticks)) = stat_cache.get(&pid) {
            rss_bytes = rss_bytes.saturating_add(rss_pages.saturating_mul(page_size));
            total_ticks = total_ticks.saturating_add(ticks);
        }
    }

    let now = Instant::now();
    let logical_cpus = std::thread::available_parallelism()
        .map(|n| n.get() as f64)
        .unwrap_or(1.0);
    // Standard Linux USER_HZ = 100 ticks/sec -> convert to 100ns units (x100_000) to reuse CpuSample
    let total_cpu_100ns = total_ticks.saturating_mul(100_000);
    let mut cpu_percent = 0.0;
    if let Ok(mut guard) = LAST_CPU.lock() {
        if let Some(prev) = guard.as_ref() {
            let dt_secs = now.duration_since(prev.at).as_secs_f64();
            if dt_secs > 0.15 && total_cpu_100ns >= prev.total_cpu_100ns {
                let cpu_secs = (total_cpu_100ns - prev.total_cpu_100ns) as f64 / 10_000_000.0;
                cpu_percent = ((cpu_secs / (dt_secs * logical_cpus)) * 100.0).clamp(0.0, 100.0);
            }
        }
        *guard = Some(CpuSample {
            at: now,
            total_cpu_100ns,
        });
    }

    let mb = (rss_bytes as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0;
    ProcessTreeStats {
        process_count: tree.len(),
        private_ram_mb: mb,
        working_set_mb: mb,
        cpu_percent: (cpu_percent * 10.0).round() / 10.0,
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn sample_moonbrowser_stats() -> ProcessTreeStats {
    ProcessTreeStats {
        process_count: 1,
        private_ram_mb: 0.0,
        working_set_mb: 0.0,
        cpu_percent: 0.0,
    }
}


/// Lightweight private-RAM-only sample for the background memory budget loop.
/// Avoids GetProcessTimes and never mutates LAST_CPU (so Resource Monitor CPU% stays accurate).
#[cfg(windows)]
pub fn sample_moonbrowser_private_ram_mb() -> f64 {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
    use windows::Win32::System::Threading::{
        GetCurrentProcessId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    let root_pid = unsafe { GetCurrentProcessId() };
    let mut parent_map: HashMap<u32, Vec<u32>> = HashMap::new();
    unsafe {
        if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut pe = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snap, &mut pe).is_ok() {
                loop {
                    parent_map
                        .entry(pe.th32ParentProcessID)
                        .or_default()
                        .push(pe.th32ProcessID);
                    if Process32NextW(snap, &mut pe).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }
    }

    let mut tree: HashSet<u32> = HashSet::new();
    let mut queue = vec![root_pid];
    tree.insert(root_pid);
    while let Some(pid) = queue.pop() {
        if let Some(children) = parent_map.get(&pid) {
            for &child in children {
                if tree.insert(child) {
                    queue.push(child);
                }
            }
        }
    }

    let mut priv_bytes: u64 = 0;
    for &pid in &tree {
        unsafe {
            if let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                let mut pmc = PROCESS_MEMORY_COUNTERS_EX {
                    cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
                    ..Default::default()
                };
                if GetProcessMemoryInfo(
                    handle,
                    (&mut pmc as *mut PROCESS_MEMORY_COUNTERS_EX).cast(),
                    std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
                )
                .is_ok()
                {
                    priv_bytes = priv_bytes.saturating_add(pmc.PrivateUsage as u64);
                }
                let _ = CloseHandle(handle);
            }
        }
    }
    priv_bytes as f64 / (1024.0 * 1024.0)
}

#[cfg(not(windows))]
pub fn sample_moonbrowser_private_ram_mb() -> f64 {
    sample_moonbrowser_stats().private_ram_mb
}

static LAST_TRIM_UNIX: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Throttled working-set trim for focus-loss / minimize events (at most once every min_interval_secs).
pub fn trim_process_tree_working_set_throttled(min_interval_secs: u64) -> usize {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let prev = LAST_TRIM_UNIX.load(std::sync::atomic::Ordering::Relaxed);
    if now.saturating_sub(prev) < min_interval_secs {
        return 0;
    }
    if LAST_TRIM_UNIX
        .compare_exchange(
            prev,
            now,
            std::sync::atomic::Ordering::SeqCst,
            std::sync::atomic::Ordering::Relaxed,
        )
        .is_err()
    {
        return 0;
    }
    trim_process_tree_working_set()
}

/// Reclaim cold working-set pages from MoonBrowser and its own child WebView2 processes ONLY.
/// Strictly scoped to descendants of GetCurrentProcessId().
#[cfg(target_os = "windows")]
pub fn trim_process_tree_working_set() -> usize {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::ProcessStatus::EmptyWorkingSet;
    use windows::Win32::System::Threading::{
        GetCurrentProcessId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA,
    };

    let root_pid = unsafe { GetCurrentProcessId() };
    let mut parent_map: HashMap<u32, Vec<u32>> = HashMap::new();
    unsafe {
        if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut pe = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snap, &mut pe).is_ok() {
                loop {
                    parent_map
                        .entry(pe.th32ParentProcessID)
                        .or_default()
                        .push(pe.th32ProcessID);
                    if Process32NextW(snap, &mut pe).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }
    }

    let mut tree: HashSet<u32> = HashSet::new();
    let mut queue = vec![root_pid];
    tree.insert(root_pid);
    while let Some(pid) = queue.pop() {
        if let Some(children) = parent_map.get(&pid) {
            for &child in children {
                if tree.insert(child) {
                    queue.push(child);
                }
            }
        }
    }

    let mut trimmed = 0usize;
    for &pid in &tree {
        unsafe {
            if let Ok(handle) = OpenProcess(
                PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION,
                false,
                pid,
            ) {
                if EmptyWorkingSet(handle).is_ok() {
                    trimmed += 1;
                }
                let _ = CloseHandle(handle);
            }
        }
    }
    trimmed
}

#[cfg(not(target_os = "windows"))]
pub fn trim_process_tree_working_set() -> usize {
    0
}

/// Toggle Windows 11 Efficiency Mode (execution-speed throttling + very low memory priority)
/// on descendant `msedgewebview2.exe` processes of this process ONLY. The root shell process
/// and unrelated processes are never touched. Returns the number of processes updated.
#[cfg(target_os = "windows")]
pub fn set_self_tree_efficiency_mode(enabled: bool) -> usize {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Threading::{
        GetCurrentProcessId, OpenProcess, ProcessMemoryPriority, ProcessPowerThrottling,
        SetProcessInformation, MEMORY_PRIORITY, MEMORY_PRIORITY_INFORMATION, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE,
        PROCESS_SET_INFORMATION,
    };

    let root_pid = unsafe { GetCurrentProcessId() };
    let mut parent_map: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut names: HashMap<u32, String> = HashMap::new();
    unsafe {
        if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut pe = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snap, &mut pe).is_ok() {
                loop {
                    parent_map
                        .entry(pe.th32ParentProcessID)
                        .or_default()
                        .push(pe.th32ProcessID);
                    let len = pe.szExeFile.iter().position(|&c| c == 0).unwrap_or(pe.szExeFile.len());
                    names.insert(pe.th32ProcessID, String::from_utf16_lossy(&pe.szExeFile[..len]));
                    if Process32NextW(snap, &mut pe).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }
    }

    let mut tree: HashSet<u32> = HashSet::new();
    let mut queue = vec![root_pid];
    tree.insert(root_pid);
    while let Some(pid) = queue.pop() {
        if let Some(children) = parent_map.get(&pid) {
            for &child in children {
                if tree.insert(child) {
                    queue.push(child);
                }
            }
        }
    }

    let mut updated = 0usize;
    for &pid in &tree {
        if pid == root_pid {
            continue;
        }
        let is_webview = names
            .get(&pid)
            .map(|n| n.eq_ignore_ascii_case("msedgewebview2.exe"))
            .unwrap_or(false);
        if !is_webview {
            continue;
        }
        unsafe {
            let Ok(handle) = OpenProcess(PROCESS_SET_INFORMATION, false, pid) else {
                continue;
            };
            let throttle = PROCESS_POWER_THROTTLING_STATE {
                Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
                ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
                StateMask: if enabled { PROCESS_POWER_THROTTLING_EXECUTION_SPEED } else { 0 },
            };
            let ok_throttle = SetProcessInformation(
                handle,
                ProcessPowerThrottling,
                (&throttle as *const PROCESS_POWER_THROTTLING_STATE).cast(),
                std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
            )
            .is_ok();
            // 1 = MEMORY_PRIORITY_VERY_LOW, 5 = MEMORY_PRIORITY_NORMAL
            let mem = MEMORY_PRIORITY_INFORMATION {
                MemoryPriority: MEMORY_PRIORITY(if enabled { 1 } else { 5 }),
            };
            let ok_mem = SetProcessInformation(
                handle,
                ProcessMemoryPriority,
                (&mem as *const MEMORY_PRIORITY_INFORMATION).cast(),
                std::mem::size_of::<MEMORY_PRIORITY_INFORMATION>() as u32,
            )
            .is_ok();
            if ok_throttle || ok_mem {
                updated += 1;
            }
            let _ = CloseHandle(handle);
        }
    }
    updated
}

#[cfg(not(target_os = "windows"))]
pub fn set_self_tree_efficiency_mode(_enabled: bool) -> usize {
    0
}

#[cfg(test)]
mod efficiency_tests {
    use super::*;

    #[test]
    fn efficiency_mode_helper_is_safe() {
        let _ = set_self_tree_efficiency_mode(true);
        let _ = set_self_tree_efficiency_mode(false);
    }
}

#[cfg(test)]
mod trim_tests {
    use super::*;

    #[test]
    fn trim_self_tree_is_safe() {
        let count = trim_process_tree_working_set();
        #[cfg(target_os = "windows")]
        assert!(count >= 1, "expected at least current process to be trimmed");
        #[cfg(not(target_os = "windows"))]
        assert_eq!(count, 0);
    }
}
