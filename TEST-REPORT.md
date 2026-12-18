# MoonBrowser v1.1.23 — Test & Benchmark Report

**Publisher:** birmurat  
**Test Environment:** Windows 11 (x64) test laptop (RTX 4080, 120 Hz display, 32 logical cores), installed `moonbrowser.exe` (**v1.1.23**, per-user NSIS installer), Linux x86_64 builds (`moonbrowser_1.1.23_amd64.deb` + `MoonBrowser-1.1.23-x86_64.AppImage`, Ubuntu 22.04 WebKitGTK 4.1 with automated `Xvfb 1280×800` headless GUI test), and Android release APK (`MoonBrowser-1.1.21-android.apk`, `versionCode = 23`), clean isolated test profiles.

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
| **Ad Blocker Score** | `https://adblock.turtlecute.org/` | **`100%`** blocked (`221,949` rules across 15 lists) | **PASS** |
| **HTML5 Capabilities (GPUScore Web 4.0)** | `https://web.gpuscore.com/` | **`76 / 76` (`100.0%`)** while keeping multi-color canvas fingerprinting 100% farbled | **PASS** |
| **Dependency Vulnerability Audit** | All **516** packages (Windows + Android) | **`0 / 516`** known advisories | **PASS** |

---

## 3. Performance, Startup, Idle RAM & 10-Tab Idle CPU

| Benchmark / Metric | MoonBrowser Result | Notes |
|---|---:|---|
| **Speedometer 3.1** *(higher is better)* | **`37.0 ± 2.4`** | Clean isolated profile |
| **JetStream 3.0** *(higher is better)* | **`284.84`** | Clean isolated profile |
| **MotionMark 1.3** *(higher is better, @ 120fps)* | **`2064.89 ± 1.22%`** | Hardware-accelerated D3D11 pipeline |
| **1-Tab Idle Private RAM** *(clean profile, lower is better)* | **`237.7–265.4 MB`** | 8 processes, clean profile (`237.7 MB` on v1.1.19 smoke check) |
| **10 Eager Live Tabs Idle CPU** *(35s settle + 10s sample)* | **`0.01%` system CPU** | Automatic background tab suspension (re-verified on v1.1.19) |
| **Cold Start (Steady State, Binary Filter Cache)** | Window **`297–314 ms`** · First paint **`458–483 ms`** | `221,949` rules hydrated in `~324 ms` |
| **Release Package Sizes** | Windows **`5.49 MB`** · Linux `.deb` **`3.95 MB`** / `.AppImage` **`78.61 MB`** · Android APK **`3.43 MB`** | Native builds for all 3 platforms |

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
