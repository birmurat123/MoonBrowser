<div align="center">

<img src="docs/assets/logo.png" alt="MoonBrowser Logo" width="96" height="96" />

# MoonBrowser

**A fast, dark, lightweight privacy browser for Windows 11 and Android.**

[![Latest Release](https://img.shields.io/github/v/release/birmurat123/MoonBrowser?style=for-the-badge&color=7c8cff)](https://github.com/birmurat123/MoonBrowser/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/birmurat123/MoonBrowser/total?style=for-the-badge&color=3ad29f)](https://github.com/birmurat123/MoonBrowser/releases)
[![Platform](https://img.shields.io/badge/Platform-Windows%2011%20%7C%20Android-191f30?style=for-the-badge)](https://github.com/birmurat123/MoonBrowser/releases/latest)
[![License](https://img.shields.io/badge/License-Freeware-262e45?style=for-the-badge)](LICENSE)

<br />

[![Download for Windows](https://img.shields.io/badge/Download%20for%20Windows%2011-v1.1.17%20(5.43%20MB)-7c8cff?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/birmurat123/MoonBrowser/releases/latest/download/MoonBrowser_1.1.17_x64-setup.exe)
&nbsp;
[![Download for Android](https://img.shields.io/badge/Download%20for%20Android-v1.1.17%20(3.42%20MB)-3ad29f?style=for-the-badge&logo=android&logoColor=white)](https://github.com/birmurat123/MoonBrowser/releases/latest/download/MoonBrowser-1.1.17-android.apk)

[Release Notes & SHA-256 Checksums](https://github.com/birmurat123/MoonBrowser/releases/latest) Â· [Windows Install Guide](docs/installing-windows.md) Â· [Android Install Guide](docs/installing-android.md) Â· [Changelog](CHANGELOG.md)

</div>

---

## Screenshots

| Dark New Tab Page | Clean Dark Browsing + Moon Shield |
|---|---|
| ![MoonBrowser Dark New Tab Page](docs/screenshots/moonbrowser-newtab.png) | ![MoonBrowser Browsing with Moon Shield](docs/screenshots/moonbrowser-browsing.png) |

---

## Features

- **Built for Speed:** Sub-second cold start (`~458 ms` first paint) and smooth hardware-accelerated scrolling at 120 Hz.
- **Sips RAM & Battery:** Inactive background tabs sleep automatically (`0.05%` idle CPU across 10 live tabs; `265.4 MB` 1-tab idle RAM on Windows) with live **Moon Control** memory monitoring.
- **Native Ad & Tracker Blocking (Moon Shield):** `221,949` built-in filter rules (`100%` adblock test score), automatic cookie banner rejection, tracking link stripping, WebRTC IP leak protection, and fingerprinting defense â€” all ON by default with zero extensions.
- **Ghost Window Over Tor:** Press `Ctrl+Shift+G` on Windows (or open a Ghost Tab with Orbot on Android) for an isolated Tor-routed window that fails closed until Tor connects, spoofs timezone/locale to `America/New_York` (`en-US`) while leaving normal windows untouched, and stops Tor completely on close.
- **Local Password Vault, 2FA & Passkeys:** AES-256-GCM + Argon2id encrypted vault stored strictly on your device. Unlocks with Windows Hello or Android biometrics, generates strong passwords/passphrases, displays live RFC 6238 2FA TOTP codes, runs on-demand k-anonymity breach checks, supports CSV import, and handles native passkeys.
- **PC â†” Phone Sync Over Local Wi-Fi:** Merge bookmarks, open tabs, and (when unlocked) passwords directly between Windows and Android using a one-time AES-256-GCM QR code. No cloud account, no relay server, and automatic port shutdown after sync.
- **Dark Themes & Layout Control:** Custom dark accent presets, per-site Force Dark Mode, High-Contrast Dark Mode, UI Scale (`90%â€“125%`), Vertical Tabs, Split Screen, and Command Palette (`Ctrl+K`).

---

## Benchmarks & Tests

Measured on Windows 11 (x64) with clean isolated profiles. See the full [Test & Benchmark Report](TEST-REPORT.md) for methodology and details.

| Metric / Test | MoonBrowser Result |
|---|---:|
| **Speedometer 3.1** *(higher is better)* | **`37.0 Â± 2.4`** |
| **JetStream 3.0** *(higher is better)* | **`284.84`** |
| **MotionMark 1.3** *(higher is better, @ 120fps)* | **`2064.89 Â± 1.22%`** |
| **Cold Start (First Paint)** | **`458 ms`** |
| **1-Tab Idle Private RAM** *(60s settle)* | **`265.4 MB`** |
| **10-Tab Idle CPU** *(background tab sleep)* | **`0.05%`** |
| **Ad & Tracker Block Score** | **`100%`** (`221,949` rules) |
| **Security & BadSSL Suite** | **`15 / 15 PASS`** |
| **HTML5 Capabilities (GPUScore Web 4.0)** | **`76 / 76 (100%)`** |
| **Tor Ghost Window Leak Tests** | **`5 / 5 PASS`** *(0 IP / DNS / WebRTC leaks)* |

---

## System Requirements

| Platform | Requirement | Package Size |
|---|---|---:|
| **Windows** | Windows 11 (x64) with built-in WebView2 Runtime â€” per-user install, no admin needed | `5.43 MB` |
| **Android** | Android 13 / 14+ (arm64 / universal native APK) | `3.42 MB` |

---

## Guides & Documentation

- [Installing on Windows 11](docs/installing-windows.md) *(includes SmartScreen walkthrough & silent install)*
- [Installing on Android](docs/installing-android.md) *(includes unknown-apps & Play Protect steps)*
- [Getting Started & Keyboard Shortcuts](docs/getting-started.md)
- [Private & Ghost Window (Tor)](docs/private-window.md)
- [Password Vault, 2FA & Passkeys](docs/password-vault.md)
- [PC â†” Phone Sync (Local Wi-Fi QR)](docs/sync.md)
- [Privacy & Security Architecture](docs/privacy.md)
- [Frequently Asked Questions](docs/faq.md)
- [Troubleshooting](docs/troubleshooting.md)

---

## Quick FAQ

- **Windows SmartScreen says *"Unknown publisher"*:** MoonBrowser is an independent freeware release by **birmurat** without a paid commercial signing certificate. Click **More info**, verify the filename is `MoonBrowser_1.1.17_x64-setup.exe`, and click **Run anyway**.
- **Android asks to allow unknown apps:** Tap **Settings â†’ Allow from this source** for your file manager, install the APK, and toggle the permission back off afterward.
- **A video call needs WebRTC:** Click the **Moon Shield** pill in the address bar and enable **Allow WebRTC** for that single site.

---

## Privacy Statement

MoonBrowser collects **zero telemetry, zero analytics, zero crash uploads, and zero browsing history**. There are no cloud accounts and no background services. Filter lists update once daily from public static lists, and password breach checks or update checks run only when you ask for them.

---

## License

MoonBrowser is freeware â€” free to use and share. All rights reserved. See [LICENSE](LICENSE).

**Copyright Â© 2026 birmurat**
