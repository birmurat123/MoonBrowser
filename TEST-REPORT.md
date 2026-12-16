# MoonBrowser v1.1.18 — Test & Benchmark Report

**Publisher:** birmurat  
**Test Environment:** Windows 11 (x64) test laptop (RTX 4080, 120 Hz display, 32 logical cores), installed `moonbrowser.exe` (**v1.1.18**, per-user NSIS installer), Linux x86_64 builds (`moonbrowser_1.1.18_amd64.deb` + `MoonBrowser-1.1.18-x86_64.AppImage`, Ubuntu 22.04 WebKitGTK 4.1), and Android release APK (`MoonBrowser-1.1.18-android.apk`, `versionCode = 20`), clean isolated test profiles.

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
| **1-Tab Idle Private RAM** *(60s settle, lower is better)* | **`265.4 MB`** | 8 processes, clean profile |
| **10 Eager Live Tabs Idle CPU** *(35s settle + 10s sample)* | **`0.05%` system CPU** | Automatic background tab suspension |
| **Cold Start (Steady State, Binary Filter Cache)** | Window **`297–314 ms`** · First paint **`458–483 ms`** | `221,949` rules hydrated in `~324 ms` |
| **Release Package Sizes** | Windows **`5.43 MB`** · Linux `.deb` **`3.86 MB`** / `.AppImage` **`78.53 MB`** · Android APK **`3.42 MB`** | Native builds for all 3 platforms |

---

## 4. Platform Integration Verification (v1.1.16 – v1.1.18)

- **Windows 11 Default Browser Detection (v1.1.16):** Detects the effective `https` handler via COM `IApplicationAssociationRegistration::QueryCurrentDefault` (falling back to `UserChoiceLatest\ProgId` and legacy `UserChoice`). Verified across two consecutive launches (`default_progid = "MoonBrowserHTML"`, `is_default_browser = true`, banner hidden).
- **External Link Opening & Single-Instance Forwarding (v1.1.17 – v1.1.18):** Verified on Windows 11 with `Start-Process "https://example.com"` (re-verified on installed `v1.1.18`: `1` MoonBrowser process, `Example Domain` loaded in new active tab, `243.8 MB` private RAM across 8 tree processes). Cold start opens directly into `tab_count = 1` without a blank new-tab page.
- **Linux WebKitGTK 4.1 Release Build (v1.1.18):** Built cleanly on Ubuntu 22.04 (`libwebkit2gtk-4.1-dev`, `libgtk-3-dev`) producing `moonbrowser_1.1.18_amd64.deb` (`3.86 MB`, with `moonbrowser.desktop` URL handlers) and `MoonBrowser-1.1.18-x86_64.AppImage` (`78.53 MB`); `0` personal path or forbidden strings across all 4 release binaries.
