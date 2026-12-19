<div align="center">

<img src="docs/assets/logo.png" alt="MoonBrowser Logo" width="96" height="96" />

# MoonBrowser

**A fast, dark, lightweight privacy browser for Windows 11, Linux, and Android.**

[![Latest Release](https://img.shields.io/github/v/release/birmurat123/MoonBrowser?style=for-the-badge&color=7c8cff)](https://github.com/birmurat123/MoonBrowser/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/birmurat123/MoonBrowser/total?style=for-the-badge&color=3ad29f)](https://github.com/birmurat123/MoonBrowser/releases)
[![Platform](https://img.shields.io/badge/Platform-Windows%20%7C%20Linux%20%7C%20Android-191f30?style=for-the-badge)](https://github.com/birmurat123/MoonBrowser/releases/latest)
[![License](https://img.shields.io/badge/License-Freeware-262e45?style=for-the-badge)](LICENSE)

<br />

[![Download for Windows](https://img.shields.io/badge/Download%20for%20Windows%2011-v1.1.25%20(5.71%20MB)-7c8cff?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/birmurat123/MoonBrowser/releases/latest/download/MoonBrowser_1.1.25_x64-setup.exe)
&nbsp;
[![Download for Linux](https://img.shields.io/badge/Download%20for%20Linux-v1.1.25%20(.deb%20%7C%20AppImage)-f5b942?style=for-the-badge&logo=linux&logoColor=black)](https://github.com/birmurat123/MoonBrowser/releases/latest)
&nbsp;
[![Download for Android](https://img.shields.io/badge/Download%20for%20Android-v1.1.25%20(3.55%20MB)-3ad29f?style=for-the-badge&logo=android&logoColor=white)](https://github.com/birmurat123/MoonBrowser/releases/latest/download/MoonBrowser-1.1.25-android.apk)

**Linux direct downloads (v1.1.25):** [`moonbrowser_1.1.25_amd64.deb` (4.15 MB)](https://github.com/birmurat123/MoonBrowser/releases/latest/download/moonbrowser_1.1.25_amd64.deb) · [`MoonBrowser-1.1.25-x86_64.AppImage` (143.82 MB)](https://github.com/birmurat123/MoonBrowser/releases/latest/download/MoonBrowser-1.1.25-x86_64.AppImage)

[Release Notes & SHA-256 Checksums](https://github.com/birmurat123/MoonBrowser/releases/latest) · [Windows Guide](docs/installing-windows.md) · [Linux Guide](docs/installing-linux.md) · [Android Guide](docs/installing-android.md) · [Changelog](CHANGELOG.md)

</div>

---

## Screenshots

| Dark New Tab Page (Windows) | Browsing + Moon Shield (Windows) | Linux Desktop (GTK / WebKitGTK) |
|---|---|---|
| ![MoonBrowser Dark New Tab Page](docs/screenshots/moonbrowser-newtab.png) | ![MoonBrowser Browsing with Moon Shield](docs/screenshots/moonbrowser-browsing.png) | ![MoonBrowser Running on Linux](docs/screenshots/linux.png) |

---

## New in v1.1.25

- **Stackable User Profiles (`Settings → Profiles`):** Choose **Minimal** (default, everything extra off), **Gamer**, **AI Hobbyist**, **Movie Geek**, **Developer**, or **Focus & Reader** — or stack multiple profiles at once. Turning a profile on enables its relevant tools automatically; every individual switch can still be toggled anytime, and anything turned off uses **zero resources**.
- **Custom Profiles & Modding:** Build your own custom profile combining any built-in features, hubs, RAM budgets, and installed extensions/mods (toggling a custom profile automatically enables/disables its bundled extensions), plus **Import / Export Profile JSON**.
- **6 Zero-Overhead Profile Tools:** **Cinema Lights-Off Dimmer (`Alt+L`)**, **Per-Tab Audio Boost (`100%–200%`)**, **Game Audio Focus** (auto-mutes background tabs), **Dark Reader Mode**, **Dark JSON Formatter**, and **Copy Page as Markdown** — strictly gated so disabled features inject zero scripts and consume zero RAM or CPU.
- **Optional Movie Hub (`moon://movies`):** Off by default, auto-enabled by **Movie Geek**, blocked in Ghost Windows, and locked on the far left like Gaming & AI Hubs. Picks a fresh daily random movie across 10 genres (120 curated films) with **Shuffle Picks**, **Watch Trailer**, and **Where to Watch** opening in normal tabs.
- **Full-Page Searchable Settings (`Ctrl+,`), 12 Languages & Signed Checksums:** Categorized Settings with live search and individual feature toggles, 12 on-demand interface languages, default 1 GB memory budget, Windows audio output selector, popunder blocker, and Ed25519-signed `SHA256SUMS.txt`.
---

## Features

- **Built for Speed:** Sub-second cold start (`~458 ms` first paint on Windows) and smooth hardware-accelerated scrolling at 120 Hz.
- **Sips RAM & Battery:** Inactive background tabs sleep automatically, and a default 1 GB memory budget keeps 10 busy tabs under 1 GB (`0.00%` idle CPU with 1 tab; about `240 MB` 1-tab idle private RAM on Windows, v1.1.24) with live **Moon Control** memory monitoring (Win32 on Windows, `/proc` on Linux).
- **One-Click Local Migration:** Automatically detects installed browser profiles on Windows and Linux so you can import bookmarks (preserving folders), history, saved passwords (straight into your encrypted local vault), open/pinned tabs, autofill, search engines, and optional cookies from up to 5 profiles at once — 100% locally with deduplication and zero background overhead. Android supports local bookmark (`.html` / `.json` / `.csv`) and password (`.csv`) import.
- **Native Ad & Tracker Blocking (Moon Shield):** `203,128` active built-in filter rules (`100%` adblock test score), automatic cookie banner rejection, tracking link stripping, WebRTC IP leak protection, and fingerprinting defense — all ON by default with zero extensions.
- **Ghost Window Over Tor:** Press `Ctrl+Shift+G` on Windows or Linux (or open a Ghost Tab with Orbot on Android) for an isolated Tor-routed window that fails closed until Tor connects, spoofs timezone/locale to `America/New_York` (`en-US`) while leaving normal windows untouched, and stops Tor completely on close.
- **Local Password Vault, 2FA & Passkeys:** AES-256-GCM + Argon2id encrypted vault stored strictly on your device. Unlocks with Windows Hello, Android biometrics, or master passphrase, generates strong passwords/passphrases, displays live RFC 6238 2FA TOTP codes, runs on-demand k-anonymity breach checks, supports CSV import, and handles native passkeys on Windows.
- **PC ↔ Phone Sync Over Local Wi-Fi:** Merge bookmarks, open tabs, and (when unlocked) passwords directly between desktop (Windows/Linux) and Android using a one-time AES-256-GCM QR code. No cloud account, no relay server, and automatic port shutdown after sync.
- **Safe Auto-Update:** MoonBrowser checks for a new version once per launch (never in a Ghost Window) and asks you: **Update now**, **Skip this version**, or **Ask again next time**. Every download comes only from this project's GitHub releases and is checked against the Ed25519-signed `SHA256SUMS.txt` before it is installed. You can also press **Check for Updates** in Settings.
- **Quick-Access Downloads:** The downloads button opens a dark panel with live progress, file sizes and one-click **Open file**, **Show in folder**, **Copy download URL** and **Remove**. History is kept locally (last 50) and never saved for Ghost or private downloads.
- **Type Right Away:** Every new tab puts the cursor in the address bar (on Android the keyboard opens too).
- **Dark Themes & Layout Control:** Custom dark accent presets, per-site Force Dark Mode, High-Contrast Dark Mode, UI Scale (`90%–125%`), Vertical Tabs, Split Screen, and Command Palette (`Ctrl+K`).

---

## Benchmarks & Tests

Every benchmark below lists the **exact MoonBrowser version**, **test date**, and **measurement conditions** it was taken under. Desktop benchmarks were measured on a Windows 11 (x64) test laptop (Intel Core i9-13900HX, 32 GB RAM, RTX 4080 Laptop GPU, 120 Hz display, AC power) using clean isolated Minimal profiles with default settings (1 GB memory budget, no optional hubs enabled). Full methodology and version history are in [TEST-REPORT.md](TEST-REPORT.md) and [BENCHMARK-METHODOLOGY.md](BENCHMARK-METHODOLOGY.md).

| Metric / Test | MoonBrowser Result | Version & Test Conditions |
|---|---:|---|
| **Speedometer 3.1** *(higher is better)* | **`42.5`** *(standalone: `42.9 ± 2.4`)* | **v1.1.24** (Dec 20, 2026) — Windows 11 x64, clean Minimal profile, AC power |
| **JetStream 3.0** *(higher is better)* | **`311.4`** | **v1.1.24** (Dec 20, 2026) — Windows 11 x64, clean Minimal profile, AC power |
| **MotionMark 1.3.1** *(higher is better, @ 120fps)* | **`2,234`** | **v1.1.24** (Dec 20, 2026) — Windows 11 x64, 120 Hz display, clean Minimal profile |
| **Cold / Warm Start (Window Ready)** | **`57 ms`** cold / **`31 ms`** warm | **v1.1.24 final** (`4094d38`, Dec 20, 2026) — median of 3 runs, native window handle ready |
| **1-Tab Idle Private RAM & CPU** | **`239.7 MB`** / **`0.00%` CPU** *(JP: `236.2 MB`)* | **v1.1.24 final** (`4094d38`, Dec 20, 2026) — Private Working Set, clean Minimal profile, hubs off |
| **10 Live Busy Tabs RAM & Idle CPU** | **`765.4 MB`** / **`0.05%` CPU** *(lazy: `300.8 MB` / `0.002%`)* | **v1.1.24 final** (`4094d38`, Dec 20, 2026) — 10 live sites, default 1 GB budget (peak `1,083.4 MB`, 3 tabs auto-slept) |
| **Ad & Tracker Block Score** | **`100%`** (`130 / 130`; `203,128` rules) | **v1.1.24** (Dec 20, 2026) — TurtleCute suite, default Moon Shield (15 lists + OpenPhish) |
| **Security & BadSSL Suite** | **`15 / 15 PASS`** | **v1.1.24** (Dec 20, 2026) — clean profile, Windows 11 WinHTTP OCSP/CRL + Moon SafeGuard |
| **HTML5 Capabilities (GPUScore Web 4.0)** | **`76 / 76 (100%)`** | **v1.1.23** (Dec 18, 2026) — Windows 11 x64, clean profile |
| **Tor Ghost Window Leak Tests** | **`5 / 5 PASS`** *(0 IP / DNS / WebRTC leaks)* | **v1.1.24** (Dec 20, 2026) — `--ghost` mode, 5 live leak-test tabs |
| **Automated Release Verification** | **83 / 83 Rust PASS · Linux GUI PASS · Ed25519 OK** | **v1.1.25** (Dec 20, 2026) — 83 Rust unit tests, 12-language checks, Ubuntu 22.04 `Xvfb 1280×800` GUI test, Android `versionCode 27` APK & signed `SHA256SUMS.txt` |

---
## System Requirements

| Platform | Requirement | Package Size (v1.1.25) |
|---|---|---:|
| **Windows** | Windows 11 (x64) with built-in WebView2 Runtime — per-user install, no admin needed | `5.71 MB` (`5,992,428` B) |
| **Linux** | 64-bit Linux (`x86_64` / `amd64`) with GTK 3 & WebKitGTK 4.1 (`libwebkit2gtk-4.1-0`, `xdg-utils`, GStreamer) | `.deb` `4.15 MB` / `.AppImage` `143.82 MB` |
| **Android** | Android 13 / 14+ (native APK, `versionCode 27`) | `3.55 MB` (`3,719,724` B) |
### Linux Platform Notes

MoonBrowser on Linux uses native GTK 3 + WebKitGTK 4.1 and includes Moon Shield, single-instance link opening, `xdg-settings` default-browser integration, Tor Ghost Windows, the local encrypted Password Vault (with 2FA TOTP), Local Wi-Fi QR Sync, `/proc` Moon Control, themes, and tab sleep. A few Windows-specific features differ on Linux:

- **Tor Ghost Window:** Uses your distribution's `tor` package (`sudo apt install tor`) rather than a bundled Tor binary.
- **Password Vault Unlock:** Unlocks via master passphrase (hardware biometric unlock and platform passkeys are Windows/Android-only).
- **TLS Certificate Revocation:** Relies on WebKitGTK / system TLS rather than Windows WinHTTP live OCSP/CRL checks.
- **Full-Page Screenshot Capture:** Use your desktop's built-in screenshot tool on Linux.

---

## Guides & Documentation

- [Installing on Windows 11](docs/installing-windows.md) *(includes SmartScreen walkthrough & silent install)*
- [Installing on Linux](docs/installing-linux.md) *(includes `.deb`, `.AppImage`, `xdg-settings`, and Tor setup)*
- [Installing on Android](docs/installing-android.md) *(includes unknown-apps & Play Protect steps)*
- [Getting Started & Keyboard Shortcuts](docs/getting-started.md)
- [Private & Ghost Window (Tor)](docs/private-window.md)
- [Password Vault, 2FA & Passkeys](docs/password-vault.md)
- [PC ↔ Phone Sync (Local Wi-Fi QR)](docs/sync.md)
- [Privacy & Security Architecture](docs/privacy.md)
- [Frequently Asked Questions](docs/faq.md)
- [Troubleshooting](docs/troubleshooting.md)
- [Security Policy](SECURITY.md)
- [Build Provenance & Release Verification](BUILD-PROVENANCE.md)
- [Benchmark & Test Methodology](BENCHMARK-METHODOLOGY.md)

---

## Quick FAQ

- **Windows SmartScreen says *"Unknown publisher"*:** MoonBrowser is an independent freeware release by **birmurat** without a paid commercial signing certificate. Click **More info**, verify the filename is `MoonBrowser_1.1.25_x64-setup.exe`, and click **Run anyway**.
- **Linux AppImage needs FUSE on Ubuntu 22.04+:** Install `libfuse2` (`sudo apt install libfuse2`), run with `--appimage-extract-and-run`, or install the compact `.deb` package (`4.15 MB`).
- **Android asks to allow unknown apps:** Tap **Settings → Allow from this source** for your file manager, install the APK, and toggle the permission back off afterward.
- **A video call needs WebRTC:** Click the **Moon Shield** pill in the address bar and enable **Allow WebRTC** for that single site.

---

## Privacy Statement

MoonBrowser collects **zero telemetry, zero analytics, zero crash uploads, and zero browsing history**. There are no cloud accounts and no background services. Filter lists update once daily from public static lists, and password breach checks or update checks run only when you ask for them.

---

## License

MoonBrowser is freeware — free to use and share. All rights reserved. See [LICENSE](LICENSE).

**Copyright © 2026 birmurat**
