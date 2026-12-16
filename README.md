# MoonBrowser v1.1.16

A fast, dark, lightweight privacy browser by **birmurat** for **Windows 11** and **Android 14+**. No extensions required, no cloud accounts, no telemetry, and no background services.

> **First time installing?** Open [`Getting Started.html`](Getting%20Started.html) in this folder for a short visual setup guide and FAQ.

## Screenshots

| Dark New Tab Page | Clean Dark Browsing + Moon Shield |
|---|---|
| ![MoonBrowser Dark New Tab Page](docs/screenshots/moonbrowser-newtab.png) | ![MoonBrowser Browsing with Moon Shield](docs/screenshots/moonbrowser-browsing.png) |

---

## What's in This Folder

| Platform | File | Size | Notes |
|---|---|---:|---|
| **Windows 11 (x64)** | `MoonBrowser_1.1.16_x64-setup.exe` | 5.42 MB | Per-user installer (no admin needed), uses Windows 11 WebView2, bundled Tor for Ghost Windows |
| **Android 14+ (Phone)** | `MoonBrowser-android.apk` | 3.42 MB | Native Android build (signed by birmurat) |
| **Quick Guide** | `Getting Started.html` | ~11 KB | One-page offline setup guide, shortcuts, and install FAQ |
| **Benchmarks & Tests** | `TEST-REPORT.md` | ~8 KB | Privacy, security, speed, and memory test results |

---

## Highlights

- **Moon Shield (ON by default):** Blocks ads, trackers, cookie banners, bounce redirects, tracking URL parameters, and WebRTC IP leaks right out of the box (`221,949` built-in rules with daily open-source list updates). Click the shield pill to view live counts or toggle Shield / WebRTC / Force Dark Mode for any single site.
- **Ghost Window (Built-in Tor):** Press `Ctrl+Shift+G` on Windows (or open a Ghost Tab with Orbot on Android) for a purple-framed private window that routes traffic and DNS through Tor, spoofs Ghost timezone/locale to `America/New_York` (`en-US`) so sites cannot correlate your local clock with Tor exits (normal windows keep your real timezone), fails closed until Tor finishes connecting, and stops Tor completely when closed.
- **Moon SafeGuard & Hardened Defaults:** Local phishing and malware checks (URLhaus + OpenPhish, zero browsing-history uploads), live OCSP/CRL revoked-certificate blocking, HTTPS-Only mode, sandboxed downloads with dangerous-file warnings, `file://` blocking, and clipboard-read protection.
- **Local Encrypted Password Vault + 2FA + Passkeys:** AES-256-GCM + Argon2id vault stored only on your device, unlocking with Windows Hello or Android biometrics. Includes a password & passphrase generator, live 2FA TOTP codes, on-demand k-anonymity breach alerts, CSV import, and native passkey support.
- **Local Wi-Fi Sync (No Cloud):** Pair your PC and phone directly over home Wi-Fi using a one-time AES-256-GCM QR code to merge bookmarks, open tabs, and (when unlocked) passwords. The temporary listener shuts down automatically right after syncing.
- **Light on RAM & Battery:** Inactive background tabs sleep/suspend automatically (`~0.05%` idle CPU with 10 live tabs; `~265 MB` 1-tab idle RAM on Windows). Includes Moon Control live RAM/CPU monitor, Split Screen, Vertical Tabs, Command Palette (`Ctrl+K`), High-Contrast mode, UI Scale (`90%–125%`), and 30s local crash recovery.

---

## Install Steps

### Windows 11
1. Close MoonBrowser if it is already running.
2. Run `MoonBrowser_1.1.16_x64-setup.exe` (silent install: `MoonBrowser_1.1.16_x64-setup.exe /S`).
3. No admin password required. Uninstall cleanly anytime from Windows Settings → Installed Apps.

### Android 14+
1. Copy `MoonBrowser-android.apk` to your phone (USB, Quick Share, or `adb install -r MoonBrowser-android.apk`).
2. Tap the file in **My Files** and install.

---

## FAQ

- **Windows says *"Windows protected your PC — Unknown publisher"* (SmartScreen):**
  MoonBrowser is an independent free build by birmurat without a paid commercial code-signing certificate, so Windows SmartScreen warns on first run. Click **More info** → confirm the filename is `MoonBrowser_1.1.16_x64-setup.exe` → click **Run anyway**.
- **Android says *"Your phone isn't allowed to install unknown apps"* or Play Protect prompts:**
  Since the APK is installed directly rather than from the Play Store, tap **Settings** → enable **Allow from this source** for My Files → go back and tap **Install** (and **More details → Install anyway** if Play Protect asks). You can switch "Allow from this source" back off afterward.
- **How do I sync bookmarks, tabs, or passwords between PC and phone?**
  Put both devices on the same Wi-Fi. On PC open **Settings → Local Wi-Fi Sync** (or `Ctrl+K` → *Local Wi-Fi Sync*) to show the QR code, then scan it with your phone's Camera or MoonBrowser Android → Settings → Local Wi-Fi Sync. Everything stays on your local Wi-Fi, end-to-end encrypted.
- **A video call or website login needs WebRTC or trackers:**
  Click the **Moon Shield** pill in the toolbar and toggle **Allow WebRTC** or pause Shield just for that site.

---

*MoonBrowser v1.1.16 · Copyright © 2026 birmurat*
