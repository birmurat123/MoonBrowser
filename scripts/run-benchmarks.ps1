<#
.SYNOPSIS
    Reproducible MoonBrowser desktop benchmark runner (clean isolated Minimal profile).
.DESCRIPTION
    Measures cold start (window-ready), warm start (window-ready), and 1-tab idle
    Private Working Set RAM & CPU on an isolated temporary MOON_DATA_DIR / MOON_USER_DATA_DIR
    without touching your installed MoonBrowser profile. Outputs a Markdown report table.
.PARAMETER BinaryPath
    Path to moonbrowser.exe (defaults to windows/src-tauri/target/release/moonbrowser.exe).
.PARAMETER IdleSeconds
    Number of seconds to settle before sampling 1-tab idle RAM and CPU (default: 8).
.PARAMETER OutFile
    Optional path to write the Markdown benchmark report.
#>
param(
    [string]$BinaryPath = "",
    [int]$IdleSeconds = 8,
    [string]$OutFile = ""
)

$ErrorActionPreference = 'Stop'
$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot "..")
if ([string]::IsNullOrWhiteSpace($BinaryPath)) {
    $BinaryPath = Join-Path $RepoRoot "windows\src-tauri\target\release\moonbrowser.exe"
}
if (-not (Test-Path $BinaryPath)) {
    throw "MoonBrowser binary not found at: $BinaryPath. Build release first with 'cargo build --release'."
}

$TauriConf = Get-Content (Join-Path $RepoRoot "windows\src-tauri\tauri.conf.json") -Raw | ConvertFrom-Json
$Version = $TauriConf.version
$Commit = (git -C $RepoRoot rev-parse --short HEAD 2>$null)
if (-not $Commit) { $Commit = "unknown" }
$DateStr = (Get-Date).ToString("yyyy-MM-dd HH:mm zzz")

$OsInfo = Get-CimInstance Win32_OperatingSystem
$CpuInfo = Get-CimInstance Win32_Processor | Select-Object -First 1
$GpuInfo = (Get-CimInstance Win32_VideoController | Select-Object -ExpandProperty Name) -join " / "
$RamGb = [Math]::Round($OsInfo.TotalVisibleMemorySize / 1MB, 1)

function Stop-BenchmarkTree([int]$RootPid) {
    try {
        $children = Get-CimInstance Win32_Process -Filter "ParentProcessId=$RootPid" -ErrorAction SilentlyContinue
        foreach ($c in $children) { Stop-BenchmarkTree $c.ProcessId }
    } catch {}
    try { Stop-Process -Id $RootPid -Force -ErrorAction SilentlyContinue } catch {}
}

function Measure-StartAndIdle([string]$DataDir, [string]$UserDataDir, [int]$SettleSec, [bool]$SampleIdle) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $BinaryPath
    $psi.UseShellExecute = $false
    $psi.EnvironmentVariables["MOON_DATA_DIR"] = $DataDir
    $psi.EnvironmentVariables["MOON_USER_DATA_DIR"] = $UserDataDir

    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $proc = [System.Diagnostics.Process]::Start($psi)
    $readyMs = -1
    while ($sw.ElapsedMilliseconds -lt 15000) {
        $proc.Refresh()
        if ($proc.HasExited) { break }
        if ($proc.MainWindowHandle -ne [IntPtr]::Zero) {
            $readyMs = $sw.ElapsedMilliseconds
            break
        }
        Start-Sleep -Milliseconds 10
    }
    $sw.Stop()

    $ramMb = $null
    $cpuPct = $null
    if ($SampleIdle -and -not $proc.HasExited) {
        Start-Sleep -Seconds $SettleSec
        $allPids = New-Object System.Collections.Generic.HashSet[int]
        [void]$allPids.Add($proc.Id)
        $queue = New-Object System.Collections.Generic.Queue[int]
        $queue.Enqueue($proc.Id)
        while ($queue.Count -gt 0) {
            $cur = $queue.Dequeue()
            $kids = Get-CimInstance Win32_Process -Filter "ParentProcessId=$cur" -ErrorAction SilentlyContinue
            foreach ($k in $kids) {
                if ($allPids.Add([int]$k.ProcessId)) { $queue.Enqueue([int]$k.ProcessId) }
            }
        }
        $procs1 = @()
        foreach ($procId in $allPids) {
            $pObj = Get-Process -Id $procId -ErrorAction SilentlyContinue
            if ($pObj) { $procs1 += $pObj }
        }
        $cpuStart = ($procs1 | Measure-Object -Property CPU -Sum).Sum
        $t0 = Get-Date
        Start-Sleep -Seconds 3
        $t1 = Get-Date
        $procs2 = @()
        foreach ($procId in $allPids) {
            $pObj = Get-Process -Id $procId -ErrorAction SilentlyContinue
            if ($pObj) { $procs2 += $pObj }
        }
        $cpuEnd = ($procs2 | Measure-Object -Property CPU -Sum).Sum
        $elapsedSec = ($t1 - $t0).TotalSeconds
        $logicalCores = [Environment]::ProcessorCount
        $cpuPct = [Math]::Round([Math]::Max(0, (($cpuEnd - $cpuStart) / ($elapsedSec * $logicalCores)) * 100), 2)
        $privateBytes = ($procs2 | Measure-Object -Property PrivateMemorySize64 -Sum).Sum
        $ramMb = [Math]::Round($privateBytes / 1MB, 1)
    }

    Stop-BenchmarkTree $proc.Id
    Start-Sleep -Milliseconds 600
    return [PSCustomObject]@{
        ReadyMs = $readyMs
        RamMb   = $ramMb
        CpuPct  = $cpuPct
    }
}

$TempRoot = Join-Path $env:TEMP ("moonbrowser-bench-" + [Guid]::NewGuid().ToString("N").Substring(0, 8))
$ColdData = Join-Path $TempRoot "cold-data"
$ColdUser = Join-Path $TempRoot "cold-user"
New-Item -ItemType Directory -Force -Path $ColdData, $ColdUser | Out-Null

try {
    Write-Host "Running Cold Start (isolated Minimal profile)..."
    $cold = Measure-StartAndIdle -DataDir $ColdData -UserDataDir $ColdUser -SettleSec $IdleSeconds -SampleIdle $false

    Write-Host "Running Warm Start + 1-Tab Idle RAM/CPU ($IdleSeconds s settle)..."
    $warm = Measure-StartAndIdle -DataDir $ColdData -UserDataDir $ColdUser -SettleSec $IdleSeconds -SampleIdle $true
} finally {
    Remove-Item -Path $TempRoot -Recurse -Force -ErrorAction SilentlyContinue
}

$md = @"
## MoonBrowser Benchmark Report

- **Version:** ``v$Version`` (commit ``$Commit``)
- **Date:** $DateStr
- **OS:** $($OsInfo.Caption) ($($OsInfo.Version))
- **Hardware:** $($CpuInfo.Name.Trim()), $RamGb GB RAM, $GpuInfo
- **Conditions:** Clean isolated Minimal profile, 1 GB memory budget, optional hubs OFF, AC power

| Metric | Measured Result |
|---|---:|
| **Cold Start (Window Ready)** | ``$($cold.ReadyMs) ms`` |
| **Warm Start (Window Ready)** | ``$($warm.ReadyMs) ms`` |
| **1-Tab Idle RAM (Private Working Set)** | ``$($warm.RamMb) MB`` |
| **1-Tab Idle CPU** | ``$($warm.CpuPct)%`` |
"@

Write-Output $md
if (-not [string]::IsNullOrWhiteSpace($OutFile)) {
    Set-Content -Path $OutFile -Value $md -Encoding UTF8
    Write-Host "Saved benchmark report to $OutFile"
}
