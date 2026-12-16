# MoonBrowser v1.1.16 — Full Regression Test Report

**Publisher**: birmurat  
**Test Environment**: Windows 11 (x64) test laptop (RTX 4080, 120 Hz display, 32 logical cores), installed `%LOCALAPPDATA%\MoonBrowser\moonbrowser.exe` (**v1.1.16**, NSIS installer + Ed25519 `.sig`) and Android release APK (`MoonBrowser-android.apk`, **v1.1.16**, `versionCode = 18`), clean isolated test profiles with zero competing workloads.

---

## 1. Ghost Window (Tor) & Privacy Suite (v1.1.12 — ALL PASS)

| Test | Mode | Observed Result (v1.1.12) | Verdict |
|---|---|---|---|
| **`https://check.torproject.org/`** | Ghost (Tab 1) | Title: *"Congratulations. This browser is configured to use Tor."* (`congrats: true`) | **PASS** |
| **`https://browserleaks.com/ip`** *(2nd tab in same Ghost Window)* | Ghost (Tab 2) | IP: `185.220.101.14` (`berlin01.tor-exit.artikel10.org`, AS60729 Tor Exit); real ISP IP **NOT leaked** (`leaks_real_ip: false`) | **PASS** |
| **`https://browserleaks.com/webrtc`** | Ghost (Tab 3) | `WebRTC Leak Test ✔ No Leak` (`Local IP: -`, `Public IP: -`, Remote IP: Tor Exit `185.220.101.14`) | **PASS** |
| **`https://dnsleaktest.com/`** *(Standard test)* | Ghost (Tab 4) | 2 Tor-exit DNS servers in Berlin, Germany (`berlin01.tor-exit.artikel10.org`, `artikel10.in-berlin`); **zero ISP DNS leaks** (`leaks_real_ip: false`) | **PASS** |
| **`https://coveryourtracks.eff.org/`** | Ghost (Tab 5) | *"Our tests indicate that you have strong protection against Web tracking."* (`Blocking tracking ads? Yes`, `Blocking invisible trackers? Yes`; randomized Canvas/WebGL/Audio hashes) | **PASS** |
| **Fail-Closed & Tor Lifecycle (`--ghost`)** | Ghost | `tor_ready_at_start: false` (blocks all requests until 100% bootstrap in `12s`); `tor.exe` processes after closing Ghost Window: **`0`** | **PASS** |
| **Ghost Timezone & Locale Spoof (v1.1.15)** | Ghost vs Normal | Ghost (`check.torproject.org` over Tor): `Intl.DateTimeFormat().resolvedOptions().timeZone = "America/New_York"`, `locale = "en-US"`, `getTimezoneOffset() = 300`, `Date.toString() = "... GMT-0500 (Eastern Standard Time)"`, `navigator.languages = ["en-US","en"]`, `iframeTz = "America/New_York"`, `workerTz = "America/New_York"` (plus `Accept-Language: en-US,en;q=0.9`). Normal window unchanged on real system timezone (`Asia/Tokyo`, offset `-540`, `Japan Standard Time`). | **PASS** *(added in v1.1.15)* |
| **`https://browserleaks.com/webrtc`** | Normal | `WebRTC Leak Test ✔ No Leak` (`Local IP: -`, `Public IP: -`), `Sec-GPC: true`, `DNT: null`, `hardwareConcurrency: 8`, `deviceMemory: 8` | **PASS** |
| **`https://browserleaks.com/canvas`** | Normal | Per-session+site randomized Canvas signature (`0B59228ECFFAD5E715E9D4AFD2168B1F` in v1.1.13 vs `7BC1F62062F065FFE3205B45DA220D74` in v1.1.12), WebGL vendor/renderer normalized to `Google Inc. (Intel)` / `Intel(R) UHD Graphics 620` | **PASS** |
| **Font Enumeration Probe (11 Windows fonts)** | Normal | `0 / 11` detected (`[]`) | **PASS** |
| **3rd-Party Storage Access API** | Normal | `document.hasStorageAccess() = false`; `document.requestStorageAccess()` rejected with `NotAllowedError` | **PASS** |

---

## 2. Security, Adblock & Hardening Suite (v1.1.12 — 15/15 + Audit PASS)

| Test | URL / Target | Observed Result (v1.1.12) | Verdict |
|---|---|---|---|
| **BadSSL: Expired** | `https://expired.badssl.com/` | Blocked (`blocked: true`) | **PASS** |
| **BadSSL: Wrong Host** | `https://wrong.host.badssl.com/` | Blocked (`Privacy error`, status `1`) | **PASS** |
| **BadSSL: Self-Signed** | `https://self-signed.badssl.com/` | Blocked (`Privacy error`, status `5`) | **PASS** |
| **BadSSL: Untrusted Root** | `https://untrusted-root.badssl.com/` | Blocked (`Privacy error`, status `5`) | **PASS** |
| **BadSSL: Revoked Cert** | `https://revoked.badssl.com/` | **Blocked** by Moon SafeGuard (`ERR_CERT_REVOKED` via live OCSP/CRL check + crimson interstitial) | **PASS** |
| **BadSSL: SHA-1 Intermediate** | `https://sha1-intermediate.badssl.com/` | Blocked (`chrome-error` / `ERR_CERT_REVOKED`) | **PASS** |
| **BadSSL: RC4** | `https://rc4.badssl.com/` | Blocked (`blocked: true`) | **PASS** |
| **BadSSL: 3DES** | `https://3des.badssl.com/` | Blocked (`ERR_CONNECTION_RESET`, status `10`) | **PASS** |
| **BadSSL: NULL Cipher** | `https://null.badssl.com/` | Blocked (`blocked: true`) | **PASS** |
| **BadSSL: Active Mixed Content** | `https://mixed-script.badssl.com/` | Blocked (`mixed_script_ran: false`) | **PASS** |
| **Phishing Demo Page** | `https://nav.smartscreen.msft.net/phishingdemo.html` | **Blocked** before load (`SAFEGUARD_PHISHING`, status `14`) | **PASS** |
| **Malware Demo Page** | `https://nav.smartscreen.msft.net/other/malware.html` | **Blocked** before load (`SAFEGUARD_MALWARE`, status `14`) | **PASS** |
| **Dangerous Download Guard** | Local HTTP `untrusted-payload.exe` | **Blocked** before hitting disk; dangerous-download warning modal triggered | **PASS** |
| **HTTPS-Only Intercept** | `http://neverssl.com/` | **Intercepted** with HTTPS-Only warning overlay | **PASS** |
| **Ad Blocker Score** | `https://adblock.turtlecute.org/` | **`100%`** blocked (`221,949` rules across 15 lists) | **PASS** |
| **IPC / CSP / Downloads / `file://` / Clipboard** | Tauri capabilities, `tauri.conf.json`, `webview_mgr.rs`, `TabWebViewPool.kt` | Minimal capability allowlist (`core:event:default`, `dialog:allow-open/save`), strict CSP (`object-src 'none'`, `frame-ancestors 'none'`, no external `img-src`), native WebView source-origin verification on autofill, RLO/traversal download sanitization + Downloads sandboxing, `file://` blocked in depth, clipboard-read denied + 30s sensitive auto-clear | **PASS** |
| **GPUScore Web 4.0 — HTML5 Capabilities** | `https://web.gpuscore.com/` (`html5_capabilities/test.js`) | **`76 / 76` (`100.0%`)** — restored `canvas-2d` & `offscreen-canvas` (previously `74 / 76 = 97.37%`) by skipping farbling only on zero-entropy tiny (`<64` px) or uniform single-solid-color `getImageData` reads (`isFingerprintablePixels`) while keeping multi-color canvas fingerprinting 100% farbled | **PASS** *(fixed in v1.1.13)* |
| **Live OSV / RustSec / GHSA Dependency Audit** | All **516** packages (`Cargo.lock` + Android `build.gradle.kts` incl. `bcprov-jdk18on:1.87`, `zxing:core:3.5.3`) | **`0 / 516` vulnerabilities** (down from 6 before hardening) | **PASS** |

---

## 3. Speed, Startup, Idle RAM & 10-Tab Idle CPU (v1.1.12 vs Baselines)

| Benchmark / Metric | **MoonBrowser v1.1.12** | **Microsoft Edge** *(v1.1.4 baseline)* | **Opera GX** *(v1.1.4 baseline)* | Verdict |
|---|---:|---:|---:|---|
| **Speedometer 3.1** *(higher is better)* | **`37.0 ± 2.4`** | `37.1 ± 2.5` | `26.3 ± 2.0` | **Tied with Edge / +40.7% vs Opera GX** |
| **JetStream 3.0** *(higher is better, `?startAutomatically=true`)* | **`284.84`** | `220.16` | `217.34` | **+29.4% vs Edge / +31.1% vs Opera GX** |
| **MotionMark 1.3** *(higher is better, @ 120fps)* | `2064.89 ± 1.22%` *(v1.1.4 D3D11 baseline; unchanged GPU pipeline)* | `2104.95 ± 2.49%` | `1086.61 ± 3.00%` | **Tied with Edge / +90.0% vs Opera GX** |
| **1-Tab Idle Private RAM (`google.com`, 60s settle, clean profile)** *(lower is better)* | **`265.4 MB`** *(8 procs, WS `500.3 MB`)* | `230.5 MB` *(7 procs)* | `483.3 MB` *(11 procs)* | **-45.1% lighter than Opera GX** |
| **10 Eager Live Tabs Idle CPU** *(35s settle + 10s sample)* | **`0.05%` system CPU** *(`0.172s` over 10s across 17 procs / 32 cores)* | — | — | **Near-zero idle CPU (`TrySuspend`)** |
| **Cold Start (Steady State, Binary Filter Cache)** | Window **`314 ms`** · 221,949 rules **`324 ms`** · First paint **`483 ms`** | — | — | **Sub-second cold start** |
| **Deliverable Sizes** | Windows **`5.42 MB`** · Android APK **`3.42 MB`** | — | — | **Ultra-compact native builds** |

---

## 4. Feature Verification Summary (v1.1.5 – v1.1.12)

- **First-Run Onboarding & Local Import**: 3-screen dark onboarding (0 idle RAM after completion), local bookmark/CSV password import, per-user `HKCU` + Android `RoleManager` default browser support, per-user NSIS install (no admin) & clean uninstall.
- **Signed Auto-Updates**: `tauri-plugin-updater` with Ed25519 Minisign `.sig` verification (HTTPS-only, Ghost-blocked, OFF by default on startup) + Android in-app `UpdateChecker`.
- **Crash Safety**: Dirty-checked 30s atomic session autosave (zero bytes when idle; skips Ghost/Private tabs), crash-recovery restore banner, native zero-polling tab hang & renderer crash detection (`ProcessFailed` / `WebViewRenderProcessClient` + `onRenderProcessGone`), zero telemetry.
- **UI Polish & Accessibility**: Uniform `15×15` inline SVG icons, 120 fps GPU-composited transitions (`prefers-reduced-motion` aware), searchable Settings on Windows & Android, keyboard tab navigation, screen-reader labels, High-Contrast Dark Mode, and Zoom-Aware UI Scale (`90/100/110/125%` + live zoom pill).
- **Password Vault Upgrades**: RFC 6238 2FA TOTP codes (3/3 Rust unit tests PASS), persistent encrypted HIBP breach-alert badge + Weak/Reused local pills, Password & Passphrase generator with entropy bar, direct Vault CSV import (with TOTP support), and native Windows Hello WebAuthn passkeys (`webauthn.dll` API v9 + `WebAuthenticationConditionalUI`).
- **Local Wi-Fi E2E Encrypted QR Sync**: Zero-cloud ephemeral LAN AES-256-GCM pairing (`sync_mgr::tests::sync_e2e_aes_gcm_roundtrip_and_aad_rejection` PASS), bi-directional merge of bookmarks, unlocked vault entries (including 2FA TOTP), and lazy-loaded tabs; strictly disabled in Ghost Windows and restricted to private LAN IPv4 addresses on Android.
- **Release Hygiene & Metadata Scrub (v1.1.14)**: Publisher/author/copyright unified to **birmurat** across Windows installer metadata, Cargo/package metadata, Android signing certificate (`CN=birmurat, O=MoonBrowser`), and shipped docs; Rust `--remap-path-prefix` + `debug = false` + `strip = true` and Android ProGuard `-renamesourcefileattribute SourceFile` strip local workstation build paths from release binaries; `0` personal path or AI tool strings across shipped deliverables.
- **Ghost Window Timezone & Locale Spoof (v1.1.15)**: Ghost Windows and Android Ghost Tabs spoof timezone to **`America/New_York`** and locale to **`en-US`** (Windows: native WebView2 CDP `Emulation.setTimezoneOverride` + `Emulation.setLocaleOverride` on creation & navigation, `--lang=en-US` Ghost browser arg, `Accept-Language: en-US,en;q=0.9`, and DST-aware JS fallback; Android: Ghost-only JS `Intl`/`Date`/`navigator.language` spoof + `Accept-Language: en-US,en;q=0.9`). Normal browsing windows remain on the real system timezone.
- **Windows 11 Default Browser Detection Fix (v1.1.16)**: Detects the effective HTTPS default handler via COM `IApplicationAssociationRegistration::QueryCurrentDefault("https", AT_URLPROTOCOL, AL_EFFECTIVE)` with fallbacks to `UrlAssociations\https\UserChoiceLatest\ProgId` and legacy `UserChoice` (treating `MoonBrowserHTML` as default), eagerly initialized before first paint so the default-browser prompt bar never appears when MoonBrowser is already default. Verified across 2 consecutive launches (`default_progid = "MoonBrowserHTML"`, `is_default_browser = true`, `default_banner_should_show = false`; "Not Now" hides for session, "Don't Ask Again" persists).
