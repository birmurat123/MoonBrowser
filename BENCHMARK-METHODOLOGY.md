# MoonBrowser — Benchmark & Test Methodology

This document describes the exact procedures, test URLs, and baseline conditions behind the results published in [TEST-REPORT.md](TEST-REPORT.md) so that anyone can independently reproduce and audit every claim.

---

## Clear Separation of Test Categories

We separate all published results into two distinct categories:

1. **Independent Third-Party Tests** — Live public test suites hosted by independent organizations (EFF, BadSSL, BrowserLeaks, DNSLeakTest, TurtleCute AdBlock Tester, GPUScore, MotionMark). Anyone can open these URLs directly in MoonBrowser and observe the exact same pass/fail behavior.
2. **Project-Run Benchmarks** — Local measurements (cold startup time, 1-tab idle RAM/CPU, 10-tab live RAM/CPU, package sizes, and automated Rust/Android unit test suites) executed on a controlled hardware/OS baseline using reproducible steps documented below.

---

## Baseline Test Environment

- **Desktop OS (Windows):** Windows 11 (x64), updated system WebView2 runtime, power mode set to Balanced/Performance on AC power.
- **Desktop OS (Linux):** Ubuntu 22.04 LTS (x86_64) with GTK 3 + WebKitGTK 4.1 (`libwebkit2gtk-4.1`).
- **Mobile OS (Android):** Android 13+ (API 33+) with current system WebView.
- **Profile state:** Fresh/clean profile with default MoonBrowser shields enabled (Ad & Tracker Blocker ON, Fingerprinting Protection ON, WebRTC Leak Protection ON, SafeGuard ON). No third-party extensions installed during baseline measurements.

---

## Version, Date & Comparison Labeling

Every benchmark table in [TEST-REPORT.md](TEST-REPORT.md) states the exact MoonBrowser version (and build commit where relevant) and the date the measurement was taken or recorded. The version-to-version history lists the previous release (v1.1.23) next to the current release, and the browser comparison lists the tested release version of each comparison browser (shown as Browser A, Browser B and Browser C). When a later build is re-measured on its own, the result is shown separately and labeled as a MoonBrowser-only pass, so it is never mixed into a same-day multi-browser comparison. Startup figures state which start marker was used (window handle ready, window shown, or first paint), because different markers are not directly comparable.

---

## 1. Independent Third-Party Tests (Reproducible by Anyone)

### Privacy & Fingerprinting
| Test | Public URL | How to Reproduce | Pass Criteria |
|---|---|---|---|
| **EFF Cover Your Tracks** | `https://coveryourtracks.eff.org/` | Click "Test Your Browser" in both Normal and Ghost Window | Reports strong protection against web tracking; tracking ads and invisible trackers blocked |
| **WebRTC IP Leak** | `https://browserleaks.com/webrtc` | Open in Normal and Ghost Window | `No Leak` — no local LAN IP and no public IP exposed via WebRTC |
| **Canvas Fingerprinting** | `https://browserleaks.com/canvas` | Open in Normal Window, reload in a fresh session | Randomized canvas hash across sessions/origins while rendering normally |
| **DNS Leak (Ghost Window)** | `https://dnsleaktest.com/` | Open Ghost Window, wait for Tor bootstrap (100%), run Standard Test | Only Tor exit DNS resolvers appear; zero ISP DNS servers |

### TLS, Certificates & Security
| Test | Public URLs | How to Reproduce | Pass Criteria |
|---|---|---|---|
| **BadSSL Invalid Certs** | `expired.badssl.com`, `wrong.host.badssl.com`, `self-signed.badssl.com`, `untrusted-root.badssl.com` | Navigate directly to each URL | Connection blocked with certificate/privacy error |
| **BadSSL Revoked & SHA-1** | `revoked.badssl.com`, `sha1-intermediate.badssl.com` | Navigate directly across 5 fresh tabs | Blocked 5/5 by SafeGuard live OCSP/CRL check (`ERR_CERT_REVOKED`) |
| **BadSSL Weak Ciphers / Mixed Content** | `rc4.badssl.com`, `3des.badssl.com`, `null.badssl.com`, `dh480.badssl.com`, `mixed-script.badssl.com` | Navigate directly to each URL | Weak ciphers blocked; active mixed script blocked (`mixed_script_ran: false`) |
| **BadSSL Valid Control** | `sha256.badssl.com` | Navigate directly | Loads normally without false-positive warnings |

### Ad Blocking & Web Capabilities
| Test | Public URL | How to Reproduce | Pass Criteria |
|---|---|---|---|
| **AdBlock Tester** | `https://adblock.turtlecute.org/` | Open with default shields enabled after filter list hydration | All ad/tracker probes blocked (network-error fail behavior, not empty 204) |
| **GPUScore Web 4.0** | `https://web.gpuscore.com/` | Run full HTML5 capabilities check | 76/76 capabilities supported while fingerprinting defenses remain active |
| **MotionMark 1.3.1** | `https://browserbench.org/MotionMark1.3.1/` | Fullscreen window, AC power, 120Hz display, run 3 iterations and report mean ± variance | Score and variance recorded as reported by the benchmark |

---

## 2. Project-Run Benchmarks (Local Measurement Procedure)

### 1-Tab Idle Private RAM & CPU
1. Launch MoonBrowser with a clean profile and open a single static tab (`https://example.com/`).
2. Wait **60 seconds** for initial hydration and JIT/GC to settle.
3. Sample total **Private Working Set** memory and **CPU %** across the MoonBrowser process tree every 1 second for **30 seconds**, then compute the average.

### 10-Tab Live RAM & Idle CPU
1. Open the fixed 10-tab benchmark set (Wikipedia, Hacker News, GitHub, BBC, Reddit, Stack Overflow, MDN, The Verge, IMDb, and the New Tab page).
2. Allow all 10 tabs to finish loading, then wait **60 seconds** to settle.
3. Sample total Private Working Set memory and CPU % across all MoonBrowser processes for **30 seconds** and record the process count and averages.

### Automated Unit & Integration Tests
- **Desktop (Rust):** `cargo test` in `windows/src-tauri` covering updater semver/allowlists, Ed25519 manifest signature verification, SHA-256 fail-closed checks, Ghost containment, SafeGuard revocation, and popunder blocking.
- **Android (Kotlin):** `gradle testDebugUnitTest` in `android` covering adblock matching, popunder blocking, Ed25519 manifest signature verification, updater fail-closed checks, and vault crypto.
- **Linux Headless GUI Check:** Automated `xvfb-run` (1280×800) smoke launch and screenshot verification in GitHub Actions (`.github/workflows/build-linux.yml`).

---

## Reporting Discrepancies

If you reproduce any test on a current release and observe a regression or discrepancy, please open an issue on the public repository with your OS version, MoonBrowser version, and reproduction steps (or use [SECURITY.md](SECURITY.md) for security-sensitive findings).

## Version & Condition Labeling

Every benchmark table in `README.md` and `TEST-REPORT.md` records the exact MoonBrowser version, test date, hardware/OS baseline (Windows 11 x64, Intel Core i9-13900HX, 32 GB RAM, RTX 4080 Laptop GPU, 120 Hz display, AC power), and profile state (clean isolated Minimal profile, default 1 GB memory budget, optional hubs off). Interactive benchmarks from `v1.1.24` (`4094d38`) and `v1.1.23` are explicitly labeled with their original versions and conditions; `v1.1.25` release verification covers 83/83 Rust unit tests, 12-language syntax checks, Linux `Xvfb 1280×800` GUI testing, signed Android APK verification, and Ed25519 manifest signing.
