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
    let (tree, stat_cache) = linux_collect_process_tree();
    let page_size = linux_page_size();
    let mut private_bytes: u64 = 0;
    let mut working_set_bytes: u64 = 0;
    let mut total_ticks: u64 = 0;
    for &pid in &tree {
        let rss_pages = stat_cache.get(&pid).map(|&(rss, _)| rss);
        let (priv_b, ws_b) = linux_pid_memory_bytes(pid, rss_pages, page_size);
        private_bytes = private_bytes.saturating_add(priv_b);
        working_set_bytes = working_set_bytes.saturating_add(ws_b);
        if let Some(&(_, ticks)) = stat_cache.get(&pid) {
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

    ProcessTreeStats {
        process_count: tree.len(),
        private_ram_mb: (private_bytes as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0,
        working_set_mb: (working_set_bytes as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0,
        cpu_percent: (cpu_percent * 10.0).round() / 10.0,
    }
}

/// Fields from `/proc/<pid>/smaps_rollup`, stored in kB as the kernel reports them.
#[cfg(any(target_os = "linux", test))]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct SmapsRollupKb {
    pss: Option<u64>,
    private_clean: Option<u64>,
    private_dirty: Option<u64>,
}

#[cfg(any(target_os = "linux", test))]
fn parse_proc_kb_line(line: &str, key: &str) -> Option<u64> {
    let rest = line.trim().strip_prefix(key)?.strip_prefix(':')?.trim();
    rest.split_whitespace().next()?.parse::<u64>().ok()
}

#[cfg(any(target_os = "linux", test))]
fn parse_smaps_rollup(content: &str) -> SmapsRollupKb {
    let mut out = SmapsRollupKb::default();
    for line in content.lines() {
        if out.pss.is_none() {
            if let Some(v) = parse_proc_kb_line(line, "Pss") {
                out.pss = Some(v);
                continue;
            }
        }
        if out.private_clean.is_none() {
            if let Some(v) = parse_proc_kb_line(line, "Private_Clean") {
                out.private_clean = Some(v);
                continue;
            }
        }
        if out.private_dirty.is_none() {
            if let Some(v) = parse_proc_kb_line(line, "Private_Dirty") {
                out.private_dirty = Some(v);
            }
        }
    }
    out
}

#[cfg(any(target_os = "linux", test))]
fn kb_to_bytes(kb: u64) -> u64 {
    kb.saturating_mul(1024)
}

#[cfg(any(target_os = "linux", test))]
fn smaps_private_bytes(rollup: &SmapsRollupKb) -> Option<u64> {
    Some(kb_to_bytes(
        rollup.private_clean?.saturating_add(rollup.private_dirty?),
    ))
}

/// `/proc/<pid>/statm` fields are page counts: size, resident, shared, ...
#[cfg(any(target_os = "linux", test))]
fn parse_statm(content: &str) -> Option<(u64, u64)> {
    let mut fields = content.split_whitespace();
    let _size = fields.next()?.parse::<u64>().ok()?;
    let resident = fields.next()?.parse::<u64>().ok()?;
    let shared = fields.next()?.parse::<u64>().ok()?;
    Some((resident, shared))
}

#[cfg(any(target_os = "linux", test))]
fn private_bytes_from_statm(resident: u64, shared: u64, page_size: u64) -> u64 {
    resident.saturating_sub(shared).saturating_mul(page_size)
}

#[cfg(target_os = "linux")]
fn linux_page_size() -> u64 {
    let n = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    if n > 0 {
        n as u64
    } else {
        4096
    }
}

#[cfg(target_os = "linux")]
fn linux_collect_process_tree() -> (HashSet<u32>, HashMap<u32, (u64, u64)>) {
    let root_pid = std::process::id();
    let mut parent_map: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut stat_cache: HashMap<u32, (u64, u64)> = HashMap::new(); // pid -> (rss_pages, cpu_ticks)

    if let Ok(entries) = std::fs::read_dir("/proc") {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(pid_str) = name.to_str() else {
                continue;
            };
            let Ok(pid) = pid_str.parse::<u32>() else {
                continue;
            };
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
    (tree, stat_cache)
}

#[cfg(target_os = "linux")]
fn linux_read_statm(pid: u32) -> Option<(u64, u64)> {
    let content = std::fs::read_to_string(format!("/proc/{pid}/statm")).ok()?;
    parse_statm(&content)
}

/// Private bytes and working-set bytes for one Linux PID.
/// Private RAM prefers `Private_Clean + Private_Dirty` from smaps_rollup.
/// Working set prefers PSS so shared libraries are not counted once per child.
#[cfg(target_os = "linux")]
fn linux_pid_memory_bytes(pid: u32, rss_pages: Option<u64>, page_size: u64) -> (u64, u64) {
    let mut private_bytes = None;
    let mut working_set_bytes = None;

    if let Ok(content) = std::fs::read_to_string(format!("/proc/{pid}/smaps_rollup")) {
        let rollup = parse_smaps_rollup(&content);
        private_bytes = smaps_private_bytes(&rollup);
        working_set_bytes = rollup.pss.map(kb_to_bytes);
    }

    if private_bytes.is_none() {
        if let Some((resident, shared)) = linux_read_statm(pid) {
            private_bytes = Some(private_bytes_from_statm(resident, shared, page_size));
        }
    }

    if working_set_bytes.is_none() {
        working_set_bytes = rss_pages.map(|pages| pages.saturating_mul(page_size));
        if working_set_bytes.is_none() {
            if let Some((resident, _)) = linux_read_statm(pid) {
                working_set_bytes = Some(resident.saturating_mul(page_size));
            }
        }
    }

    (private_bytes.unwrap_or(0), working_set_bytes.unwrap_or(0))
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

/// Lightweight private-RAM-only sample for the background memory budget loop.
/// Never mutates LAST_CPU (so Resource Monitor CPU% stays accurate).
#[cfg(target_os = "linux")]
pub fn sample_moonbrowser_private_ram_mb() -> f64 {
    let (tree, stat_cache) = linux_collect_process_tree();
    let page_size = linux_page_size();
    let mut private_bytes: u64 = 0;
    for &pid in &tree {
        let rss_pages = stat_cache.get(&pid).map(|&(rss, _)| rss);
        let (priv_b, _) = linux_pid_memory_bytes(pid, rss_pages, page_size);
        private_bytes = private_bytes.saturating_add(priv_b);
    }
    private_bytes as f64 / (1024.0 * 1024.0)
}

#[cfg(not(any(windows, target_os = "linux")))]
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
        SetProcessInformation, MEMORY_PRIORITY, MEMORY_PRIORITY_INFORMATION,
        PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        PROCESS_POWER_THROTTLING_STATE, PROCESS_SET_INFORMATION,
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
                    let len = pe
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(pe.szExeFile.len());
                    names.insert(
                        pe.th32ProcessID,
                        String::from_utf16_lossy(&pe.szExeFile[..len]),
                    );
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
                StateMask: if enabled {
                    PROCESS_POWER_THROTTLING_EXECUTION_SPEED
                } else {
                    0
                },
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
mod linux_memory_parse_tests {
    use super::*;

    const SAMPLE_SMAPS_ROLLUP: &str = "\
00400000-7ffd2b3ff000 ---p 00000000 00:00 0                          [rollup]
Rss:                8192 kB
Pss:                1536 kB
Pss_Dirty:           900 kB
Pss_Anon:            800 kB
Pss_File:            736 kB
Pss_Shmem:             0 kB
Shared_Clean:       6656 kB
Shared_Dirty:          0 kB
Private_Clean:       512 kB
Private_Dirty:      1024 kB
Referenced:         8192 kB
Anonymous:          1024 kB
";

    #[test]
    fn parse_smaps_rollup_reads_pss_and_private_pages() {
        let rollup = parse_smaps_rollup(SAMPLE_SMAPS_ROLLUP);
        assert_eq!(rollup.pss, Some(1536));
        assert_eq!(rollup.private_clean, Some(512));
        assert_eq!(rollup.private_dirty, Some(1024));
        assert_eq!(smaps_private_bytes(&rollup), Some((512 + 1024) * 1024));
        assert_eq!(kb_to_bytes(rollup.pss.unwrap()), 1536 * 1024);
    }

    #[test]
    fn parse_smaps_rollup_ignores_pss_anon_and_missing_fields() {
        let rollup = parse_smaps_rollup(
            "Pss_Anon: 800 kB\nPss_File: 10 kB\nPrivate_Dirty: 40 kB\nRss: 100 kB\n",
        );
        assert_eq!(rollup.pss, None);
        assert_eq!(rollup.private_clean, None);
        assert_eq!(rollup.private_dirty, Some(40));
        assert_eq!(smaps_private_bytes(&rollup), None);
    }

    #[test]
    fn parse_smaps_rollup_rejects_malformed_numbers() {
        let rollup = parse_smaps_rollup(
            "Pss: not-a-number kB\nPrivate_Clean:\nPrivate_Dirty: xx kB\nPss:\n",
        );
        assert_eq!(rollup, SmapsRollupKb::default());
        assert_eq!(parse_smaps_rollup(""), SmapsRollupKb::default());
        assert_eq!(
            parse_proc_kb_line("Private_Clean 12 kB", "Private_Clean"),
            None
        );
    }

    #[test]
    fn parse_statm_reads_resident_and_shared_pages() {
        assert_eq!(parse_statm("1458 505 478 5 0 123 0\n"), Some((505, 478)));
        assert_eq!(private_bytes_from_statm(505, 478, 4096), (505 - 478) * 4096);
    }

    #[test]
    fn parse_statm_handles_malformed_and_shared_larger_than_resident() {
        assert_eq!(parse_statm(""), None);
        assert_eq!(parse_statm("1458 505"), None);
        assert_eq!(parse_statm("1458 xx 478"), None);
        assert_eq!(parse_statm("abc 1 2 3"), None);
        assert_eq!(private_bytes_from_statm(10, 40, 4096), 0);
        assert_eq!(private_bytes_from_statm(8, 3, 16384), 5 * 16384);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_private_ram_sample_is_positive() {
        let mb = sample_moonbrowser_private_ram_mb();
        assert!(mb > 0.0, "expected live private RAM for the test process");

        let stats = sample_moonbrowser_stats();
        assert!(stats.private_ram_mb > 0.0);
        assert!(stats.working_set_mb > 0.0);
        assert!(stats.process_count >= 1);
    }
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
        assert!(
            count >= 1,
            "expected at least current process to be trimmed"
        );
        #[cfg(not(target_os = "windows"))]
        assert_eq!(count, 0);
    }
}
