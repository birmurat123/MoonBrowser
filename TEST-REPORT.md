# MoonBrowser — Test & Benchmark Report

> For exact reproducible steps, hardware/OS baselines, and the separation between independent third-party tests and project-run benchmarks, see [BENCHMARK-METHODOLOGY.md](BENCHMARK-METHODOLOGY.md).

## Current source verification (v1.1.34 tree, 27 Dec 2026)

This section describes the current desktop + Android architecture and the automated checks run on this tree. Historical release measurements below are unchanged.

**Architecture (current):**
- Desktop UI is a Tauri 2 chrome (`windows/src`) talking to a Rust host (`windows/src-tauri`). Windows pages run in WebView2; Linux pages run in WebKitGTK 4.1.
- Ghost Windows use a separate Tor profile and fail closed until Tor is ready. Optional features stay off by default.
- Detached (satellite) windows on Windows now start in their own engine folder so they no longer share the main window's audio process. Session cookies are handed off in a short-lived file under the local data directory, and only from the ordinary browsing profile. Private, container, and Ghost sessions are not copied. Handoff cookies are applied to the satellite browsing profile after the first normal tab WebView exists. Ghost Windows are unchanged.
- Android is a native Kotlin app with a pooled WebView, Moon Shield, optional LAN Sync, and a local vault. Background WebViews pause on tab switch; session writes for tab switches are coalesced.
- Download progress polling on Windows runs only while a download is active. Shield counter UI updates are coalesced.
- The Windows download poller parks while idle instead of waking every 2 seconds. Working-set trims run after startup, tab suspend/close, and minimize, not on a 30-second timer while the user is browsing. The tab strip is rebuilt only when the visible tab signature changes. Android auto-sleep leaves pinned tabs awake.
- Critical desktop and Android files (session, bookmarks, history, settings, downloads, vault, filter lists) are written to a temp file, flushed, then renamed. Plain http(s) host extraction uses a fast path and falls back to the full URL parser. Android downloads that would overwrite an existing file get a ` (n)` suffix.
- Navigation scheme checks ignore embedded control characters and block SVG data URLs. New Tab background and extension install IPC require an absolute user-chosen path. Android cancels unknown app schemes, and phone/mail/map links open another app only after a user gesture. Session state is written as compact JSON.
- Task Manager grouping of MoonBrowser and its WebView2 processes is decided by Windows and the WebView2 runtime. The Processes tab groups those processes when WebView2 publishes this app as the work-unit owner. The Details tab always lists `msedgewebview2.exe` separately. AppUserModelID affects the taskbar, not Task Manager. A job object does not create that grouping and can interfere with the WebView2 sandbox, so none was added. Detached windows keep their own engine folder, so they can appear as a separate WebView2 group.

| Check | Details | Result |
|-------|---------|--------|
| **Rust tests (Linux)** | `cargo test --locked` in `windows/src-tauri` | **136 PASS / 0 FAIL** *(1 ignored)* |
| **Frontend i18n tests** | `node --test windows/frontend-tests/i18n.test.mjs` | **6 / 6 PASS** |
| **JavaScript syntax** | `node --check` on `windows/src/*.js` and all 11 locale files | **PASS** |
| **Android unit tests** | `./gradlew testDebugUnitTest` | **93 run, 92 passed, 0 failed, 1 skipped** |
| **Settings translations** | 18 previously missing settings strings present in all 11 locale files; locale key sets match | **PASS** |
| **Save-path checks** | Screenshot, PDF, PNG, bookmarks, settings, and vault export/import IPC reject relative / unexpected paths; vault files use `.moonvault` | **PASS** (unit tests) |

Windows `cargo test` and the NSIS installer build run in GitHub Actions on this pull request. Interactive Windows stream capture of a detached window was not re-measured on this Linux agent.

---

**Publisher:** birmurat  
**Test Environment:** Windows 11 (x64) test laptop (RTX 4080, 120 Hz display, 32 logical cores), Windows 11 NSIS installer (`MoonBrowser_1.1.26_x64-setup.exe`, `5.74 MB`), Linux x86_64 builds (`moonbrowser_1.1.26_amd64.deb`, `4.17 MB` + `MoonBrowser-1.1.26-x86_64.AppImage`, `143.84 MB`, Ubuntu 22.04 WebKitGTK 4.1 with automated `Xvfb 1280×800` headless GUI test), and Android release APK (`MoonBrowser-1.1.26-android.apk`, `3.55 MB`, `versionCode = 28`), clean isolated test profiles. Note: interactive browser benchmarks below list the exact version (`v1.1.24` / `v1.1.23`) and measurement conditions on every row; `v1.1.26` keeps the Minimal default profile identical with all new profile tools and Movie Hub strictly opt-in (zero overhead when off), clean isolated test profiles.

---

## 0a. v1.1.30 Verification (Dec 22, 2026)

| Check | Details | Result |
|-------|---------|--------|
| **Rust Unit & Integration Tests** | cargo test on Windows 11 x64 (v1.1.30) | **123 PASS / 0 FAIL** *(1 ignored, 0 warnings)* |
| **JavaScript syntax** | node --check on all modified and new JS files | **PASS** |
| **Source hygiene** | Scan of the v1.1.30 diff for personal paths, secrets, debug flags and third-party browser names | **PASS** |

## 0b. v1.1.29 Windows Auto-Updater Hotfix Verification (Dec 21, 2026)

| Check | Details | Result |
|-------|---------|--------|
| **Windows auto-updater fix** | Detached WMI helper (job breakaway fallback), waits for moonbrowser.exe unlock, silent-install fallback to interactive setup, always relaunches MoonBrowser; logged to %TEMP%\moonbrowser-updater.log | **PASS** (simulated parent-kill and fallback runs) |
| **Rust Unit & Integration Tests** | cargo test --lib on Windows 11 x64 (v1.1.29) | **120 PASS / 0 FAIL** *(1 ignored)* |

## 0. v1.1.28 Release Verification & A/B Benchmark (Dec 21, 2026)

| Check | Scope & Conditions | Result |
|---|---|---|
| **Rust Unit & Integration Tests** | `cargo test --lib` on Windows 11 x64 (`v1.1.28`), `0` release compiler warnings | **118 PASS / 0 FAIL** *(1 ignored)* |
| **Active 4-Tab Working Set (`v1.1.27` vs `v1.1.28`)** | Windows 11 x64, clean isolated profiles, same 4-tab workload | **`490.07 MB` → `83.01 MB` (5.9x lower, -83.1%)** *(WebView2: `450.53 MB` → `80.17 MB`)* |
| **Minimized 4-Tab Working Set (`v1.1.27` vs `v1.1.28`)** | Windows 11 x64, clean isolated profiles, same 4-tab workload | **`429.37 MB` → `27.53 MB` (15.6x lower, -93.6%)** *(WebView2: `389.82 MB` → `26.85 MB`)* |
| **Idle `moon://newtab` Working Set (`v1.1.27` vs `v1.1.28`)** | Windows 11 x64, clean isolated profile | **`349.50 MB` → `17.98 MB` (19.4x lower, -94.9%)** |
| **Startup (ready) & Idle Tokio Threads** | Windows 11 x64, clean isolated profile | **`364 ms` → `330 ms`** · **`47` → `21` threads** |
| **Localization & Live Smoke Tests** | All 12 locales (`0` missing keys, `0` clipped elements), tab suspend/resume, WebGL2, MP4 playback, `moon://bookmarks`, `moon://settings`, DoH & VPN/Proxy defaults OFF | **PASS** |
| **Linux x86_64 CI & GUI Test** | Ubuntu 22.04 WebKitGTK 4.1 `.deb` + `.AppImage` build and `Xvfb 1280×800` headless runtime GUI test (run `50656143021`) | **PASS** |
| **Android Release APK** | `gradle assembleRelease` (`versionCode=30`, `versionName=1.1.28`), signed release keystore | **PASS** |
| **Release Package Sizes (`v1.1.28`)** | Windows `5.91 MB` (`6,198,704` B) · Linux `.deb` `4.38 MB` (`4,592,348` B) · Linux `.AppImage` `144.04 MB` (`151,038,456` B) · Android `.apk` `3.58 MB` (`3,752,488` B) | **Verified** |
| **Ed25519 Manifest Signature** | `SHA256SUMS.txt` signed with release key (`bbb4af0b...e99`), valid copy verified, tampered copy rejected | **PASS** |

---
## 0a. v1.1.27 Release Verification (Dec 20, 2026)

| Check | Scope & Conditions | Result |
|---|---|---|
| **Rust Unit Tests** | `cargo test` on Windows 11 x64 (`v1.1.27`), 0 release compiler warnings, including Ed25519 fail-closed, SSRF, userscript, Vault zeroization & download filename checks | **106 / 106 PASS** |
| **Linux x86_64 CI & GUI Test** | Ubuntu 22.04 WebKitGTK 4.1 `.deb` + `.AppImage` build and `Xvfb 1280×800` headless runtime GUI test (commit `662e98b`) | **PASS** |
| **Android Release APK** | `gradle assembleRelease` (`versionCode=29`, `versionName=1.1.27`), signed release keystore | **PASS** |
| **Reproducible Benchmark (`v1.1.27`)** | `scripts/run-benchmarks.ps1` (clean Minimal profile, 1 GB budget, hubs OFF): 1-tab idle Private Working Set **210.5–212.4 MB**, **0% idle CPU** | **Verified** |
| **Release Package Sizes (`v1.1.27`)** | Windows `5.85 MB` (`6,136,159` B) · Linux `.deb` `4.31 MB` (`4,522,718` B) · Linux `.AppImage` `143.98 MB` (`150,972,920` B) · Android `.apk` `3.58 MB` (`3,752,492` B) | **Verified** |
| **Ed25519 Manifest Signature** | `SHA256SUMS.txt` signed with release key (`bbb4af0b...e99`), valid copy verified, tampered copy rejected | **PASS** |

---
## 0b. v1.1.26 Release Verification (Dec 20, 2026)

| Check | Scope & Conditions | Result |
|---|---|---|
| **Rust Unit Tests** | `cargo test` on Windows 11 x64 (`v1.1.26`), including the middle-click background default/round-trip test and Ed25519 fail-closed checks | **84 / 84 PASS** |
| **Frontend Syntax Checks** | `node --check` on `windows/src/features.js` + `windows/src/menus.js` | **PASS** |
| **Linux x86_64 CI & GUI Test** | Ubuntu 22.04 WebKitGTK 4.1 `.deb` + `.AppImage` build and `Xvfb 1280×800` headless runtime GUI test (commit `caab0f1`) | **PASS** |
| **Android Release APK** | `gradle assembleRelease`, `apksigner verify --print-certs` (`CN=birmurat, O=MoonBrowser`), `aapt2` badging (`versionCode=28`, `versionName=1.1.26`) | **PASS** |
| **Release Package Sizes (`v1.1.26`)** | Windows `5.74 MB` (`6,018,769` B) · Linux `.deb` `4.17 MB` (`4,373,682` B) · Linux `.AppImage` `143.84 MB` (`150,825,464` B) · Android `.apk` `3.55 MB` (`3,719,724` B) | **Verified** |
| **Ed25519 Manifest Signature** | `SHA256SUMS.txt` signed with release key (`bbb4af0b...e99`), valid copy verified, tampered copy rejected | **PASS** |

---

## 0. v1.1.25 Release Verification (Dec 20, 2026)

| Check | Scope & Conditions | Result |
|---|---|---|
| **Rust Unit Tests** | `cargo test` on Windows 11 x64 (`v1.1.25`), including stackable profile union, custom profile lifecycle, script-extras zero-overhead gating, Movie Hub opt-in defaults, and Ed25519 fail-closed checks | **83 / 83 PASS** |
| **Frontend & 12-Language Checks** | `node --check` on `windows/src/features.js` + all 12 locale bundles | **PASS** |
| **Linux x86_64 CI & GUI Test** | Ubuntu 22.04 WebKitGTK 4.1 `.deb` + `.AppImage` build and `Xvfb 1280×800` headless runtime GUI test | **PASS** |
| **Android Release APK** | `gradle assembleRelease`, `apksigner verify --print-certs` (`CN=birmurat, O=MoonBrowser`), `aapt2` badging (`versionCode=27`, `versionName=1.1.25`) | **PASS** |
| **Release Package Sizes (`v1.1.25`)** | Windows `5.71 MB` (`5,992,428` B) · Linux `.deb` `4.15 MB` (`4,349,728` B) · Linux `.AppImage` `143.82 MB` (`150,809,080` B) · Android `.apk` `3.55 MB` (`3,719,724` B) | **Verified** |
| **Ed25519 Manifest Signature** | `SHA256SUMS.txt` signed with release key (`bbb4af0b...e99`), valid copy verified, tampered copy rejected | **PASS** |

---
## 1. Ghost Window (Tor) & Privacy Suite

| Test | Mode | Observed Result | Verdict |
|---|---|---|---|
| **`https://check.torproject.org/`** | Ghost (Tab 1) | *"Congratulations. This browser is configured to use Tor."* (`congrats: true`) | **PASS** |
| **`https://browserleaks.com/ip`** *(2nd tab in same Ghost Window)* | Ghost (Tab 2) | Routes through Tor exit IP; real ISP IP **not leaked** | **PASS** |
| **`https://browserleaks.com/webrtc`** | Ghost (Tab 3) | `WebRTC Leak Test ✔ No Leak` (`Local IP: -`, `Public IP: -`) | **PASS** |
| **`https://dnsleaktest.com/`** *(Standard test)* | Ghost (Tab 4) | Tor-exit DNS resolvers only; **zero ISP DNS leaks** | **PASS** |
| **`https://coveryourtracks.eff.org/`** | Ghost (Tab 5) | *"Our tests indicate that you have strong protection against Web tracking."* (blocking tracking ads & invisible trackers; randomized Canvas/WebGL/Audio hashes) | **PASS** |
| **Fail-Closed & Tor Lifecycle (`--ghost`)** | Ghost | Blocks all traffic until 100% bootstrap (`~12s`); `0` lingering `tor.exe` processes after closing Ghost Window | **PASS** |
| **Ghost Timezone & Locale Spoof (v1.1.15)** | Ghost vs Normal | Ghost: `timeZone = "America/New_York"`, `locale = "en-US"`, `getTimezoneOffset() = 300`, `Eastern Standard Time`, `navigator.languages = ["en-US","en"]`, matching inside iframes & Web Workers (`Accept-Language: en-US,en;q=0.9`). Normal window unchanged on real system timezone. | **PASS** |
| **`https://browserleaks.com/webrtc`** | Normal | `WebRTC Leak Test ✔ No Leak` (`Local IP: -`, `Public IP: -`), `Sec-GPC: true`, `DNT: null`, `hardwareConcurrency: 8`, `deviceMemory: 8` | **PASS** |
| **`https://browserleaks.com/canvas`** | Normal | Per-session+site randomized Canvas signature; normalized WebGL vendor/renderer | **PASS** |
| **Font Enumeration Probe (11 Windows fonts)** | Normal | `0 / 11` system fonts detected | **PASS** |
| **3rd-Party Storage Access API** | Normal | `document.hasStorageAccess() = false`; `requestStorageAccess()` rejected with `NotAllowedError` | **PASS** |

---

## 2. Security, Adblock & Hardening Suite (15/15 + Audit PASS)

| Test | URL / Target | Observed Result | Verdict |
|---|---|---|---|
| **BadSSL: Expired** | `https://expired.badssl.com/` | Blocked | **PASS** |
| **BadSSL: Wrong Host** | `https://wrong.host.badssl.com/` | Blocked (`Privacy error`) | **PASS** |
| **BadSSL: Self-Signed** | `https://self-signed.badssl.com/` | Blocked (`Privacy error`) | **PASS** |
| **BadSSL: Untrusted Root** | `https://untrusted-root.badssl.com/` | Blocked (`Privacy error`) | **PASS** |
| **BadSSL: Revoked Cert** | `https://revoked.badssl.com/` | Blocked by Moon SafeGuard (`ERR_CERT_REVOKED` via live OCSP/CRL check) | **PASS** |
| **BadSSL: SHA-1 Intermediate** | `https://sha1-intermediate.badssl.com/` | Blocked (`ERR_CERT_REVOKED`) | **PASS** |
| **BadSSL: RC4** | `https://rc4.badssl.com/` | Blocked | **PASS** |
| **BadSSL: 3DES** | `https://3des.badssl.com/` | Blocked (`ERR_CONNECTION_RESET`) | **PASS** |
| **BadSSL: NULL Cipher** | `https://null.badssl.com/` | Blocked | **PASS** |
| **BadSSL: Active Mixed Content** | `https://mixed-script.badssl.com/` | Blocked (`mixed_script_ran: false`) | **PASS** |
| **Phishing Demo Page** | `https://nav.smartscreen.msft.net/phishingdemo.html` | Blocked before load (`SAFEGUARD_PHISHING`) | **PASS** |
| **Malware Demo Page** | `https://nav.smartscreen.msft.net/other/malware.html` | Blocked before load (`SAFEGUARD_MALWARE`) | **PASS** |
| **Dangerous Download Guard** | Local HTTP `.exe` test | Blocked before hitting disk; dangerous-download warning shown | **PASS** |
| **HTTPS-Only Intercept** | `http://neverssl.com/` | Intercepted with HTTPS-Only warning overlay | **PASS** |
| **Ad Blocker Score** | `https://adblock.turtlecute.org/` | **`130 / 130`** blocked (v1.1.24, after the blocked-request fix). v1.1.24 final (`4094d38`, Dec 20, 2026): `126 / 126` TurtleCute ad/tracker hosts blocked by the Windows engine (`203,128` active rules across 15 lists + OpenPhish) | **PASS** |
| **Real ad-heavy sites** | canyoublockit extreme test, speedtest.net, weather.com, Daily Mail, Forbes, Yahoo, YouTube | No visible ad slots or ad frames on any site; no pre-roll or feed ads on YouTube | **PASS** |
| **HTML5 Capabilities (GPUScore Web 4.0)** | `https://web.gpuscore.com/` | **`76 / 76` (`100.0%`)** while keeping multi-color canvas fingerprinting 100% farbled | **PASS** |
| **Dependency Vulnerability Audit** | All **516** packages (Windows + Android) | **`0 / 516`** known advisories | **PASS** |

---

## 2a. MoonBrowser Version-to-Version Benchmark History

Same Windows 11 test laptop throughout. Each column names the build and the date it was measured or recorded, so results can be traced to a specific version. Memory is total **Private Working Set** across the MoonBrowser process tree unless noted.

| Benchmark | v1.1.23 (recorded in the v1.1.23 report, Dec 18, 2026) | v1.1.24 initial build (Dec 19–20, 2026, before the idle-overhead optimization) | v1.1.24 final release (`4094d38`, Dec 20, 2026) |
|---|---:|---:|---:|
| **Startup** | Window `297–314 ms` / First paint `458–483 ms` (steady state, binary filter cache) | Cold `131 ms` / Warm `72 ms` (window ready) | Cold **`57 ms`** / Warm **`31 ms`** (median of 3 runs, native window handle ready; a different start marker than the earlier columns, so not directly comparable) |
| **1-Tab Idle Private RAM** | `237.7–265.4 MB` (`237.7 MB` clean baseline) | `274.6 MB` | **`239.7 MB`** (English); **`236.2 MB`** in Japanese (`ja`), confirming the 12 languages add no memory overhead |
| **1-Tab Idle CPU** | `0.00%` | `0.01%` | **`0.00%`** (English); `0.003%` (Japanese) |
| **10 Live Busy Tabs Private RAM** | Not recorded for v1.1.23 | Before the memory budget: `1,495 MB` (early v1.1.24) / With the default 1 GB budget: `730–878 MB` | **`765.4 MB`** settled with the default 1 GB budget (peak `1,083.4 MB`, 3 background tabs auto-slept); `300.8 MB` on a lazy-loaded 10-tab start. Earlier optimized build (`0a59993`): `820.4 MB` (trimmed from `1,167.5 MB`) |
| **10-Tab Idle CPU** | `0.01%` (10 eager live tabs, 35 s settle + 10 s sample) | Before the budget: `0.60%` / With the budget: `0.24–0.48%` | **`0.05%`** (10 active busy tabs, measured with automation attached); **`0.002%`** lazy-loaded |
| **Automated unit tests** | Rust 36 of 37 (1 live-network test could not reach its host) / Android 13 passed, 1 skipped / Frontend 2/2 | - | Windows Rust **78/78** / Android **20 passed, 0 failed, 1 skipped** / Frontend **7/7** |

The 10-tab figure of `1,554 MB` quoted elsewhere in this report is the pre-budget early v1.1.24 measurement recorded on Dec 20, 2026; the v1.1.23 report does not list a 10-tab memory figure.

---

## 2b. v1.1.24 Browser Comparison (same laptop, same day, fresh profiles)

Intel Core i9-13900HX, 32 GB RAM, RTX 4080 Laptop GPU, Windows 11, on AC power. Every browser was run with a brand-new profile and its default settings.

**Test date:** Dec 20, 2026 (same-day multi-browser pass). **Versions tested:** MoonBrowser **v1.1.24** (initial build, with the default 1 GB memory budget) · Browser A **159** · Browser B **142** · Browser C **142**.

| Test | MoonBrowser v1.1.24 (initial build) | Browser A 159 | Browser B 142 | Browser C 142 |
|---|---:|---:|---:|---:|
| Speedometer 3.1 (higher is better) | **42.5** | 42.6 | 38.4 | 31.1 |
| JetStream 3.0 (higher is better) | **311.4** | 310.4 | 309.8 | 251.8 |
| MotionMark 1.3.1 (higher is better) | 2,234 | **2,639** | 2,575 | 2,304 |
| RAM, 1 tab | 357 MB | **313 MB** | 987 MB | 946 MB |
| RAM, 10 busy sites after 60 s | **730–878 MB** | 2,219 MB | 2,991 MB | 2,423 MB |
| Idle CPU, 10 busy sites | **0.24%** | 0.56% | 1.18% | 1.45% |
| 8 ad-heavy news sites: requests | **1,214** | 1,820 | 1,697 | 1,654 |
| 8 ad-heavy news sites: data downloaded | **14.9 MB** | 20.0 MB | 18.9 MB | 18.9 MB |
| 8 ad-heavy news sites: pages fully loaded within 20 s | **7 / 8** | 6 / 8 | 3 / 8 | 5 / 8 |

Browsers A, B and C are three popular desktop browsers built on the same page engine, tested in the stable release versions shown in the column headers.

**MoonBrowser v1.1.24 final release (`4094d38`, Dec 20, 2026), re-measured after the idle-overhead optimization (MoonBrowser only; Browsers A, B and C were not re-run):**

| Metric (Private Working Set) | v1.1.24 final (`4094d38`) |
|---|---:|
| 1-tab idle RAM | **239.7 MB** (English) · **236.2 MB** (Japanese) |
| 1-tab idle CPU | **0.00%** |
| 10 live busy tabs RAM, default 1 GB budget | **765.4 MB** settled (peak 1,083.4 MB, 3 background tabs auto-slept) · 300.8 MB lazy-loaded |
| 10-tab idle CPU | **0.05%** (automation attached) · 0.002% lazy-loaded |

These final figures use the Private Working Set procedure in [BENCHMARK-METHODOLOGY.md](BENCHMARK-METHODOLOGY.md). The "RAM, 1 tab" row above (357 MB) comes from the same-day multi-browser pass and is not the same measurement, so compare browsers only within the table above.

Notes: Speedometer and JetStream measure the shared page engine, so all browsers built on it land within a few percent of each other. The memory figures for MoonBrowser include the new 1 GB memory budget (least recently used background tabs sleep; a tab where you typed something never does). Before the budget, 10 tabs used 1,554 MB.

---

## 3. Performance, Startup, Idle RAM & 10-Tab Idle CPU

| Benchmark / Metric | MoonBrowser Result | Notes |
|---|---:|---|
| **Speedometer 3.1** *(higher is better)* | **`42.9 ± 2.4`** | v1.1.24, clean isolated profile |
| **JetStream 3.0** *(higher is better)* | **`241.99`** | v1.1.24; stock engine on the same laptop the same day: `240.32` (no overhead from the protections) |
| **MotionMark 1.3.1** *(higher is better, @ 120fps)* | **`1363.10 ± 2.82%`** | v1.1.24 (v1.1.23: `2064.89` on a cooler run; same-day control run did not finish) |
| **1-Tab Idle Private RAM** *(clean profile, lower is better)* | **`239.7 MB`**, idle CPU **`0.00%`** | v1.1.24 final (`4094d38`, Dec 20, 2026); `236.2 MB` in Japanese. v1.1.23: `237.7 MB`, `0.00%` |
| **10 Live Tabs** *(Wikipedia, HN, GitHub, BBC, Reddit, Stack Overflow, MDN, The Verge, IMDb)* | **`765.4 MB`** settled private RAM, idle CPU **`0.05%`** | v1.1.24 final (`4094d38`, Dec 20, 2026) with the default 1 GB memory budget (peak `1,083.4 MB`, 3 background tabs auto-slept; `300.8 MB` / `0.002%` CPU lazy-loaded). Earlier optimized build `820.4 MB`; v1.1.24 initial with budget `730–878 MB`; before the budget `1,495–1,554 MB` |
| **10 Eager Live Tabs Idle CPU** *(35s settle + 10s sample)* | **`0.00%` system CPU** | Automatic background tab suspension (re-verified on v1.1.24) |
| **Cold Start (Window Ready)** | Cold **`57 ms`** · Warm **`31 ms`** | v1.1.24 final (`4094d38`, Dec 20, 2026), median of 3 runs, native window handle ready. Earlier v1.1.24 window-ready run: `131 ms` / `72 ms`; v1.1.23: window `297–314 ms`, first paint `458–483 ms` |
| **Release Package Sizes** | Windows **`5.67 MiB`** · Linux `.deb` **`3.95 MB`** / `.AppImage` **`78.61 MB`** · Android APK **`3.55 MiB`** | Windows NSIS installer (5,942,179 bytes) and Android release APK (3,719,724 bytes) rebuilt from the v1.1.24 final source, Dec 20, 2026; Linux sizes as previously recorded |

---

## 4. Platform Integration Verification (v1.1.16 – v1.1.21)

- **Windows 11 Default Browser Detection (v1.1.16):** Detects the effective `https` handler via COM `IApplicationAssociationRegistration::QueryCurrentDefault` (falling back to `UserChoiceLatest\ProgId` and legacy `UserChoice`). Verified across consecutive launches (`default_progid = "MoonBrowserHTML"`, `is_default_browser = true`, banner hidden).
- **External Link Opening & Single-Instance Forwarding (v1.1.17 – v1.1.21):** Verified on Windows 11 with cold start + `Start-Process "https://example.org"`: `1` MoonBrowser process before and after external link forwarding, clean 1-tab private RAM **`237.7 MB`** (`0.00%` idle CPU), 10-tab eager idle CPU **`0.01%`**, and OS SQLite DLL confirmed **not loaded** during normal browsing.
- **One-Click Multi-Browser Local Import (v1.1.19 – v1.1.21):** Tested read-only against 4 real local browser profiles on the Windows 11 test machine (`5` bookmarks with folder hierarchy, `4,713` history entries, `13` locally decrypted passwords + `3` app-bound entries routed cleanly to the CSV fallback, `54` open/pinned tabs, `218` autofill entries, `20` search engines, `0` locked-file errors).
- **True Borderless Fullscreen Video & F11 (v1.1.21):** Verified live on installed Windows 11 `v1.1.21`: entering HTML5 video fullscreen transitions from maximized `(-8,-8)-(1928,1040)` (`viewport=1920×957` with taskbar) to exact full-monitor borderless `(0,0)-(1920,1080)` (`viewport=1920×1080`, zero browser UI, zero taskbar); both `Esc` and `F11` exit cleanly and restore exact `(-8,-8)-(1928,1040)` maximized state (`restored=True`). Linux WebKitGTK fullscreen (`enter-fullscreen`/`leave-fullscreen` + `F11`) and Android immersive `onShowCustomView` fullscreen built cleanly with zero new dependencies.
- **Linux WebKitGTK 4.1 Headless GUI & Release Verification (v1.1.20 – v1.1.21):** Built cleanly on Ubuntu 22.04 (`libwebkit2gtk-4.1-dev`, `libgtk-3-dev`) producing `moonbrowser_1.1.21_amd64.deb` (`3.95 MB`) and `MoonBrowser-1.1.21-x86_64.AppImage` (`78.61 MB`), passing the automated `xvfb-run` (`1280×800`) 20s headless GUI screenshot check (`docs/screenshots/linux.png`); `0` personal path or forbidden strings across all 4 release binaries.

## 5. v1.1.23 Verification

| Area | What was run | Result |
|---|---|---|
| Rust unit tests (`cargo test`, Windows) | Updater (semver, drafts/prereleases, skip logic, URL/redirect allowlist, SHA-256 fail-closed, Ghost suppression), popup profile + Ghost containment, sign-in hosts never blocked, protocol-handler blocking, password-export allowlist, downloads history + safe open path, adblock list checks | 36 of 37 pass. The one failure is the live-network test `winhttp_revocation_check_live`: the public revoked-certificate test host could not be reached on this network (it passed earlier the same day, and that code did not change) |
| Ad/tracker test hosts (Windows lists) | `check_turtlecute_hosts_on_windows_lists` | Pass, no missed hosts |
| Android unit tests (Gradle) | Updater, skip logic, redirect allowlist, SHA-256 fail-closed, Ghost/proxy suppression, downloads history + safe open | 13 passed, 1 skipped (existing optional test) |
| Frontend tests (`node --test`) | New tab focuses + selects the address bar after the tab is attached; release notes and download names never use `innerHTML` | 2/2 pass |
| Real app, Windows release build | New tab → address bar focused; **Check for Updates** against the live GitHub release → "You're up to date."; real file download → panel shows it as completed with size and Open / Show in folder / Copy URL / Remove; history saved | Pass |
| Linux CI (Ubuntu, WebKitGTK 4.1) | Build `.deb` + `.AppImage` and headless GUI start with screenshot | Pass |
| Android release build | Signed APK, versionCode 25 / 1.1.23 | Pass |

**Not verified automatically:** a full "Continue with Google" login with a real account (needs an interactive sign-in), a live Linux ad-block page test (the Linux blocker code did not change since v1.1.22), and installing an update end to end (needs a newer public release than 1.1.23).

## 6. v1.1.24 Verification

| Area | What was run | Result |
|---|---|---|
| Rust unit tests (`cargo test --lib`, Windows) | All existing suites plus the new extension, hub, settings, browser-identity, verification-exemption, release-signature, popup-guard, audio-output and AI Hub code | 72/72 pass |
| Dependency audits | RustSec (`cargo audit`, 472 crates), `npm audit` | 0 known vulnerabilities |
| Frontend tests (`node --test`) | Address bar focus, safe text rendering | 2/2 pass |
| Android unit tests (Gradle `testDebugUnitTest`) | Existing suites plus memory-pressure tab trimming, popup guard, release signature and bookmark import limits | 17 run: 16 passed, 0 failed, 1 skipped (optional cross-platform vault test; its fixture file is generated separately) |
| Linux build (Ubuntu, WebKitGTK 4.1) | Compile check plus CI `.deb` + `.AppImage` with headless GUI start | Pass |
| Real app, Windows release build (throwaway profile) | First-run use-case step (Gaming + AI + Lite) pins the Gaming Hub and AI Hub and applies Lite limits; Gaming Hub loads free games and deals with images; AI Hub detects local tools; bookmark folders show on the bar and in the manager; HTML and JSON bookmark export/import keeps folders and skips duplicates; folder rename/delete; settings export/import; Turkish interface; tab moved to its own window and the main window drops it; What's New opens once after a version change | Pass |
| Privacy check | Links opened from a private tab's right-click menu stay private | Fixed in code (new tab now copies the source tab's private flag); not clicked through by hand |
| Human-verification pages (Cloudflare) | Always-challenged test page and a CheapShark deal link, all protections on | Pass. Root causes fixed: page-vs-worker identity mismatch (identity now set inside the engine), request headers touched on data-carrying requests, and font/iframe defenses on challenge pages |
| Privacy after the fix (example.com) | Plugin list hidden (page and iframes), GPC on, installed fonts hidden, canvas and WebRTC protected, no listable internal markers, consistent browser identity in page and workers | Pass |
| Hub tabs | Typing an address on the Gaming Hub opens a new tab; the hub tab stays on its hub | Pass |
| Memory budget (new default, 1 GB) | 10 busy sites: least recently used background tabs sleep until the browser is back under budget; a tab where text was typed (real keystrokes only) stays awake and keeps the text | Pass (820.4 MB, trimmed from 1,167.5 MB; typed text kept) |
| Ad blocking | Blocked requests now fail like a network error instead of returning an empty success, so ad scripts and ad-block tests see them as blocked (turtlecute went from 4/130 to 130/130) | Pass |
| Revoked certificates | `revoked.badssl.com`, 5 fresh runs | Fixed: a slow revocation server no longer counts as "fine" (one retry with more time), and a new tab's first page is stopped too. 5/5 blocked (was about 2 in 3) |
| BadSSL suite | Expired, wrong host, self-signed, untrusted root, SHA-1 intermediate, RC4, 3DES, NULL, DH480, TLS 1.0/1.1, mixed script | All blocked; `sha256.badssl.com` loads normally |
| Privacy sites | EFF Cover Your Tracks: strong protection, tracking ads and invisible trackers blocked; browserleaks WebRTC: no local or public IP | Pass |

**Not verified automatically:** right-click menus and native folder drop-downs clicked by hand, the tab-drag gesture itself (the move command it calls was tested), installing a real extension from a store, and the Ollama download (it needs the user's consent and a large download).


### 6b. v1.1.24 Interface Languages

Twelve interface languages: English, Türkçe, Español, 日本語, 简体中文, हिन्दी, Deutsch, Français, Português, Русский, 한국어, Italiano. English is built in; every other language is a separate file under `windows/src/locales/` that loads only when that language is picked, so English startup parses no extra dictionary data (the startup script is about 8 KB smaller than before because the Turkish strings moved out too).

| Check | Result |
|-------|--------|
| Rust unit tests (`cargo test --lib`) | 80 passed, 0 failed (new: language allowlist, unsafe codes fall back to `en`, settings import, native menu labels) |
| Android unit tests (`testDebugUnitTest`) | 21 run, 21 passed (new `LanguagesTest`: 4) |
| Real app, Windows release build (throwaway profile) | Settings language list shows all 12 by native name; switching to 日本語 and Español updates the interface and New Tab date right away; switching back restores English; no script errors |
| Idle check, English, fresh profile (rough, 10 s sample after 30 s) | About 230 MB private memory, 0.01% CPU; same range as the previous build measured the same way |
