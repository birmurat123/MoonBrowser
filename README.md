<div align="center">

<img src="docs/assets/logo.png" alt="MoonBrowser Logo" width="96" height="96" />

# MoonBrowser

**A fast, dark, lightweight privacy browser for Windows 11, Linux, and Android.**

[![Latest Release](https://img.shields.io/github/v/release/birmurat123/MoonBrowser?style=for-the-badge&color=7c8cff)](https://github.com/birmurat123/MoonBrowser/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/birmurat123/MoonBrowser/total?style=for-the-badge&color=3ad29f)](https://github.com/birmurat123/MoonBrowser/releases)
[![Platform](https://img.shields.io/badge/Platform-Windows%20%7C%20Linux%20%7C%20Android-191f30?style=for-the-badge)](https://github.com/birmurat123/MoonBrowser/releases/latest)
[![License: GPL-3.0](https://img.shields.io/badge/License-GPL--3.0-262e45?style=for-the-badge)](LICENSE)

<br />

[![Download for Windows](https://img.shields.io/badge/Download%20for%20Windows%2011-v1.1.35-7c8cff?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/birmurat123/MoonBrowser/releases/download/v1.1.35/MoonBrowser_1.1.35_x64-setup.exe)
&nbsp;
[![Download for Linux](https://img.shields.io/badge/Download%20for%20Linux-v1.1.35%20(.deb%20%7C%20AppImage)-f5b942?style=for-the-badge&logo=linux&logoColor=black)](https://github.com/birmurat123/MoonBrowser/releases/tag/v1.1.35)
&nbsp;
[![Download for Android](https://img.shields.io/badge/Download%20for%20Android-v1.1.35-3ad29f?style=for-the-badge&logo=android&logoColor=white)](https://github.com/birmurat123/MoonBrowser/releases/download/v1.1.35/MoonBrowser-1.1.35-android.apk)

**Linux direct downloads (v1.1.35):** [`moonbrowser_1.1.35_amd64.deb` (4.46 MB)](https://github.com/birmurat123/MoonBrowser/releases/download/v1.1.35/moonbrowser_1.1.35_amd64.deb) · [`MoonBrowser-1.1.35-x86_64.AppImage` (144.12 MB)](https://github.com/birmurat123/MoonBrowser/releases/download/v1.1.35/MoonBrowser-1.1.35-x86_64.AppImage)

[Release Notes & SHA-256 Checksums](https://github.com/birmurat123/MoonBrowser/releases/latest) · [Windows Guide](docs/installing-windows.md) · [Linux Guide](docs/installing-linux.md) · [Android Guide](docs/installing-android.md) · [Changelog](CHANGELOG.md)


Website: [birdev.men](https://birdev.men/projects/moonbrowser)
</div>

---

## Screenshots

| Dark New Tab Page (Windows) | Browsing + Moon Shield (Windows) | Linux Desktop (GTK / WebKitGTK) |
|---|---|---|
| ![MoonBrowser Dark New Tab Page](docs/screenshots/moonbrowser-newtab.png) | ![MoonBrowser Browsing with Moon Shield](docs/screenshots/moonbrowser-browsing.png) | ![MoonBrowser Running on Linux](docs/screenshots/linux.png) |

---

## New in v1.1.35 (Windows, Android & Linux)

- **Address Bar Suggestions:** While you type, the address bar suggests matching open tabs, bookmarks, and history. Ghost and private windows never suggest history.
- **Reader Mode Upgrades:** Night, Sepia, and Paper themes, line spacing, reading time, and a progress bar on desktop; font and spacing controls on Android.
- **Password Vault:** Search includes notes, saved passwords can be shown or hidden, and deleting a login asks for a second click.
- **Tabs & Downloads:** `Ctrl+Shift+D` duplicates a tab, tab menus can close other tabs, and failed or cancelled downloads can be retried.
- **Ghost Window Cleanup (Windows):** Closing a Ghost Window now removes its temporary profile, and leftover folders from closed Ghost Windows are removed at startup.
- Includes everything from v1.1.34 below.

---

## New in v1.1.34 (Windows & Linux)

- **Optional Microsoft SmartScreen (Windows):** SmartScreen reputation checks were always on in earlier versions. They are now off unless you turn them on in `Settings → Privacy & Shields`, because they send the addresses you visit to Microsoft. They never run in Ghost Windows. Windows' own "SmartScreen for Microsoft Edge" setting must also be on.
- **Working Audio Output Picker (Windows):** Choose a speaker or headset for one tab or for the whole browser. Websites cannot see your device names unless you gave them the microphone.
- **Sound & Picture in Streams (Windows):** People watching a MoonBrowser window through Discord and similar apps can hear page sound, and the picture keeps moving when other windows cover MoonBrowser. A tab moved into its own window now plays sound from that window's own engine, so a stream of only the detached window can include page audio. Ghost Windows keep their separate Tor profile.
- **No Gap in Page Protection (Windows):** Pages opened at the moment you change a privacy setting now keep their fingerprinting protection.
- **Live Download Progress (Windows & Linux):** Active downloads show real progress and finished ones are marked complete. On Windows, the extra built-in downloads popup no longer appears.
- The Android version number matches the desktop release, with no feature changes. Includes everything from v1.1.33 below.

---

## New in v1.1.33 (Windows, Android & Linux)

Safest, Fastest, And most Private — v1.1.33 is a security and privacy release for Windows, Android, and Linux.

- **Hardened Middle-Click Tabs (Windows & Linux):** Middle-clicking a link uses a secret token unique to each tab, and each real middle-button press can open at most one tab. Web pages can no longer forge these requests to open tabs or send you to unwanted sites.
- **User-Gesture Password Autofill (Windows, Linux & Android):** Saved logins fill only after you click, tap, focus, or type in a login field, never silently on page load and never when a page script asks. Private/Ghost tabs are never autofilled.
- **Stronger Popup Blocking (Windows & Linux):** Popups started by page scripts without a user gesture are blocked when "Block Popups & Popunders" is on.
- **Linux Security Parity:** Linux now has the same middle-click, autofill, and popup protections as Windows, plus the prompt to save passwords after you sign in.
- **256-bit Mutual-Auth LAN Sync (Android):** Account-free LAN Sync now uses a random 256-bit pairing key instead of a short PIN. Both devices prove they know the key before any data is sent, and transfers stay encrypted with AES-256-GCM. Passwords are never synced.
- **Private/Ghost Cookie Isolation (Android):** On devices whose WebView cannot separate private profiles, cookies from Private/Ghost tabs are wiped when the last private tab closes, and normal-tab cookies are restored.
- **Favicon Cleanup:** Clearing browsing history now also deletes cached site icons, including downloads that were still finishing.
- Includes everything from v1.1.32 below.

---

## New in v1.1.32

### Windows
- **Container-Tab Privacy & Proxy Fix:** Container tabs now inherit the same WebRTC leak protection, third-party cookie blocking, VPN/proxy, and custom DNS settings as normal tabs. If a container's storage folder is temporarily locked by a closing process (for example right after changing VPN settings), the tab retries once and falls back to a separate isolated profile instead of the normal profile.
- **Missing-Tab Fixes:** The tab strip now scrolls to new tabs, supports mouse-wheel scrolling, and fades at the edge when more tabs are hidden. Fixed swallowed middle-clicks inside embedded frames, lost tabs when a page redraws a link mid-click, and blank popups from container tabs.
- **Resource Savings:** When the window is fully covered by other windows, pages pause drawing while continuing to run, cutting covered-window CPU by ~99% (`1,405M` → `13M` cycles/s) and resuming within a second of uncovering. Disk saves while opening sites are batched 4× more efficiently (`16` → `4` file write events), while closing normally still saves everything immediately.

### Android

- **Account-Free LAN Sync:** Sync bookmarks, open tabs, and settings between devices on the same Wi-Fi using a pairing PIN. Transfers are encrypted with AES-256-GCM (key derived from the PIN), the host listens on local Wi-Fi only while turned on, and passwords are never synced. No account or cloud server is required.
- **Userscript Install from URL & Presets:** Install a userscript directly from an HTTPS `.user.js` link, and install or remove built-in presets with one tap.
- **Touch Drag-to-Reorder Tabs:** Press and drag a tab in the tab switcher to move it into a new order.
- **Per-Site Zoom:** Set a page zoom from `50%` to `200%` for each site from the Site controls sheet, remembered per site.
- **High-Contrast Dark Offline Error Pages:** When a page cannot load, MoonBrowser now shows its own dark error page with high-contrast text that stays easy to read, including before Force Dark is turned on.
- Every new optional feature is **off by default** and uses **zero resources** while disabled. Includes everything from v1.1.31 below.

## New in v1.1.31 (Android)

- **Crash & Freeze Fixes:** Fixed a crash that could happen when reopening MoonBrowser after Android closed it in the background (your tabs are restored, with a **Restore** or **Fresh** choice), and a Settings freeze that could happen after changing an option while the proxy was off.
- **One-Handed Bottom Toolbar:** Move the address bar and navigation buttons to the bottom of the screen, and choose which buttons appear.
- **Background Audio & Video Playback:** Keep media playing when you switch apps or lock the screen.
- **Keep Links in Browser & Hide "Open in App" Banners:** Stop websites from handing links off to other apps, and hide banners that ask you to open their app. Smarter per-site Force Dark from the Moon Shield panel.
- **Tab Groups, Pinning & Reordering:** Organize tabs into named groups, pin important tabs so they cannot be closed by accident, and reorder them in the tab switcher.
- **One-Tap Page Translation:** Translate the current page with one tap and tap again to restore the original. Online translation is blocked in Private and Ghost tabs.
- **Bookmark & Settings Backup:** Export bookmarks as HTML or a full backup as JSON, and import either later — no account needed, and passwords and vault data are never included.
- **Per-Site Controls:** Set Notifications, JavaScript, and Autoplay (Default, Allow, or Block) for each site from the address-bar shield.
- **Userscripts, Media Saver, Multiple Profiles & Mobile DevTools:** An upgraded userscripts manager, a cookie-aware Page Media Saver with Reader Mode themes and font size, isolated browser profiles, and a lightweight DevTools panel with Console, Network, and Page views.
- Every new optional feature is **off by default** and can be turned on in Settings. See [Android Features](#android-features) for details. Includes every v1.1.30 improvement.

## New in v1.1.30

- **Docked Developer Tools:** A new right-side Developer Tools panel opens with F12 (or Inspect / Console from the right-click menu) and docks beside the page. It includes Elements (DOM tree, styles, computed styles and attributes), Console (with error and warning badges and a command line), Network and Storage views, powered by the native WebView2 DevTools protocol bridge. Available in all 12 interface languages.
- **Download Started Card:** When a download begins, a small card now appears under the Downloads button showing the file name and progress, so you can see the download started without opening the downloads panel.
- **Bookmark Folder & Overflow Favicons:** Bookmarks inside folders and in the bookmarks bar overflow menu now show their site favicons, loaded live and from the local disk cache, with a letter fallback when no icon is available.
- **Faster Uploads & Background Transfers:** File uploads are up to 6.7x faster because large upload bodies are no longer copied through the request filter on every chunk. Tabs with active uploads or downloads are no longer suspended in the background, and the JavaScript heap limit is raised to 512 MB for heavy web apps. Ghost Windows keep full request filtering for Tor fail-closed protection.
- **Cross-Origin Browser Games:** Fixed web games and embedded frames from other origins that could stop working when the browser tried to read a cross-origin frame window.
- Includes every v1.1.29 fix and all earlier features.

## New in v1.1.29

- **Windows Auto-Updater Hotfix:** The in-app **Update and Restart** on Windows could close the browser without installing the update or reopening it, because the update helper ran inside MoonBrowser's own process tree and ended when the browser exited. The helper now starts outside that process tree (through the Windows WMI service, with a job breakaway fallback), logs each step to %TEMP%\moonbrowser-updater.log, waits for MoonBrowser to exit and release moonbrowser.exe, checks the silent installer result and falls back to the interactive setup if it fails, and always relaunches MoonBrowser afterward. Ed25519 and SHA-256 update verification are unchanged.
- Includes every v1.1.28 feature and the v1.1.27 vs v1.1.28 benchmark results below.

## New in v1.1.28

- **Major Memory & Efficiency Upgrade:** Up to **5.9x lower** active multi-tab RAM (`490.07 MB` → `83.01 MB`), **15.6x lower** minimized RAM (`429.37 MB` → `27.53 MB`), and **19.4x lower** idle RAM (`349.50 MB` → `17.98 MB`) via native Windows 11 Efficiency Mode for background tabs, fast lossless background tab suspension, and a leaner engine footprint.
- **Smart Bookmarks, Local Favicons & Speed Dial Sync:** New full-page `moon://bookmarks` Manager (`Ctrl+Shift+O`) with drag-and-drop folders, one-click Auto-Organize, 100% local visit usage `%` badges, interactive unused-bookmark cleanup, privacy-first direct-origin local favicons (disabled in Ghost Windows), and automatic Speed Dial population on bookmark import.
- **Opt-In Custom DNS (DoH) & VPN/Proxy Routing:** Strictly off by default in `Settings → Privacy & Shields`. Supports Cloudflare, Quad9, Mullvad, AdGuard, validated custom HTTPS DoH endpoints, local VPN/Tor SOCKS5 bridges, and custom proxies with bypass lists and one-click IP/DNS leak check.
- **Tab-Strip Reliability Fix:** Newly opened background tabs on heavy pages stay visible immediately without getting overwritten by stale snapshots.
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

## Android Features

MoonBrowser for Android is a native Kotlin app with Moon Shield, Ghost Tabs over Tor, the local encrypted Password Vault, and the same dark design as desktop. **Every optional feature below is off by default and uses zero resources while disabled** — turn on only what you want in **Settings**. All features are available in all 12 interface languages.

- **One-Handed Ergonomics:** Move the address bar and navigation buttons to the bottom of the screen with the **Bottom toolbar (one-handed)** option, which stays above the keyboard while typing. Choose which of the 12 toolbar buttons appear: Back, Forward, Reload / Stop, Home, New tab, Tabs, Share, Bookmarks, Find in page, Reader mode, Force dark, and Settings.
- **Background Audio & Video Playback:** Keep audio and video playing when the app is in the background or the screen is locked, with playback controls in the notification.
- **Link Guard & Annoyance Blocking:** **Keep links in browser** stops websites from handing links off to other apps, and **Hide "Open in app" banners** hides "Open in app", "Continue in app", and "Get the app" banners. Smarter per-site **Force Dark** from the Moon Shield panel handles pages that are already dark, and pages that fail to load show a high-contrast dark offline error page that stays easy to read.
- **Tab Organization:** Group tabs into named groups (rename, collapse, expand, or ungroup), pin important tabs so they are protected from accidental closing, and touch drag-to-reorder tabs in the tab switcher.
- **One-Tap Full-Page Translation:** Translate the current page in place with one tap, and tap again to restore the original. Online translation is automatically disabled in Private and Ghost tabs for privacy.
- **Per-Site Controls:** Tap the shield in the address bar to set Notifications, JavaScript, Autoplay media (Default, Allow, or Block), and page Zoom (`50%–200%`) for the current site, or reset that site's settings.
- **Account-Free Portability & LAN Sync:** Export bookmarks as a standard HTML file or a full backup (bookmarks, settings, and more) as JSON, and import either later. Passwords and vault data are never included. **Account-free LAN Sync** merges bookmarks, open tabs, and settings between devices on the same Wi-Fi, encrypted with AES-256-GCM and protected by a pairing PIN — no account or cloud server required, and the host listens only while turned on.
- **Power-User Tools (All Opt-In):**
  - **Userscripts Manager:** Add, edit, turn on or off, and delete userscripts with `@match`, `@include`, and `@exclude` rules; install from an HTTPS `.user.js` URL or from built-in presets. Userscripts never run on internal or non-web pages, and are disabled in Private and Ghost tabs.
  - **Cookie-Aware Media Saver & Reader Mode:** Save page images, videos, and audio, including media that needs the site's session cookies. Reader Mode offers Dark, Sepia, and Light themes with adjustable font size.
  - **Multiple Profiles:** Keep separate profiles with their own bookmarks, history, and settings, and switch, rename, or delete them.
  - **Mobile DevTools:** A lightweight panel with Console logs, recent Network requests, and Page info including `localStorage`, opened from the Command Palette.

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
| **Automated Release Verification** | **118 / 118 Rust PASS · Linux GUI PASS · Ed25519 OK** | **v1.1.28** (Dec 21, 2026) — 118 Rust unit/integration tests (`0` failed, `1` ignored), `0` release compiler warnings, all 12 locales verified (`0` missing keys, `0` clipped elements), live multi-tab smoke test, Ubuntu 22.04 `Xvfb 1280×800` GUI test, Android `versionCode 30` APK & signed `SHA256SUMS.txt` |
| **Windows Release Verification** | **161 / 161 Rust PASS · Ghost Window cleanup** | **v1.1.35** (Dec 28, 2026) — 161 Rust unit/integration tests passed (`0` failed, `1` ignored), 18 / 18 frontend tests, NSIS installer (`6.03 MB`, `6,321,568` B) |
| **Android Release Verification** | **103 / 103 PASS · signed APK verified** | **v1.1.35** (`versionCode 37`, Dec 28, 2026) — 103 Android unit tests passed (`0` failed, `1` skipped), signed release APK (`4.03 MB`, `4,221,864` B), APK signature verified |

### v1.1.27 vs v1.1.28 Memory & Startup Comparison

Measured on Windows 11 (x64) with clean isolated profiles and the same 4-tab workload:

| Metric | `v1.1.27` | `v1.1.28` | Improvement |
|---|---:|---:|---:|
| **Active 4-Tab Total Working Set** | `490.07 MB` | **`83.01 MB`** | **5.9x lower (-83.1%)** |
| **Active 4-Tab WebView2 Working Set** | `450.53 MB` | **`80.17 MB`** | **5.6x lower (-82.2%)** |
| **Minimized 4-Tab Total Working Set** | `429.37 MB` | **`27.53 MB`** | **15.6x lower (-93.6%)** |
| **Minimized 4-Tab WebView2 Working Set** | `389.82 MB` | **`26.85 MB`** | **14.5x lower (-93.1%)** |
| **Idle `moon://newtab` Working Set** | `349.50 MB` | **`17.98 MB`** | **19.4x lower (-94.9%)** |
| **Startup (ready)** | `364 ms` | **`330 ms`** | **34 ms faster** |
| **Idle Tokio Threads** | `47` | **`21`** | **-26 threads** |

---
## System Requirements

| Platform | Requirement | Package Size |
|---|---|---:|
| **Windows** | Windows 11 (x64) with built-in WebView2 Runtime — per-user install, no admin needed | `6.03 MB` (`6,321,568` B, v1.1.35) |
| **Linux** | 64-bit Linux (`x86_64` / `amd64`) with GTK 3 & WebKitGTK 4.1 (`libwebkit2gtk-4.1-0`, `xdg-utils`, GStreamer) | `.deb` `4.46 MB` / `.AppImage` `144.12 MB` (v1.1.35) |
| **Android** | Android 13 / 14+ (native APK) | `4.03 MB` (`4,221,864` B, v1.1.35, `versionCode 37`) |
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

- **Windows SmartScreen says *"Unknown publisher"*:** MoonBrowser is an independent open-source release by **birmurat** without a paid commercial signing certificate. Click **More info**, verify the filename is `MoonBrowser_1.1.35_x64-setup.exe`, and click **Run anyway**.
- **Linux AppImage needs FUSE on Ubuntu 22.04+:** Install `libfuse2` (`sudo apt install libfuse2`), run with `--appimage-extract-and-run`, or install the compact `.deb` package (`4.42 MB`).
- **Android asks to allow unknown apps:** Tap **Settings → Allow from this source** for your file manager, install the APK, and toggle the permission back off afterward.
- **A video call needs WebRTC:** Click the **Moon Shield** pill in the address bar and enable **Allow WebRTC** for that single site.

---

## Privacy Statement

MoonBrowser collects **zero telemetry, zero analytics, zero crash uploads, and zero browsing history**. There are no cloud accounts and no background services. Filter lists update once daily from public static lists, and password breach checks or update checks run only when you ask for them.

---

## Building from Source

MoonBrowser is open source. The full source code for Windows, Linux, and Android lives in this repository.

**Windows 11 (Tauri 2 + Rust)** — requires [Rust](https://rustup.rs) (stable, MSVC toolchain), Visual Studio Build Tools with the C++ workload and Windows SDK, and [Node.js](https://nodejs.org) 20+:

~~~powershell
cd windows
npm install
npm run tauri build
~~~

The NSIS installer is written to `windows/src-tauri/target/release/bundle/nsis/`.

**Linux (Tauri 2 + Rust / WebKitGTK 4.1)** — on Ubuntu 22.04 or newer, install `libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libssl-dev patchelf` plus Rust and Node.js 20+, then:

~~~bash
cd windows
npm install
npx tauri build --config src-tauri/tauri.linux.conf.json
~~~

The `.deb` and `.AppImage` packages are written to `windows/src-tauri/target/release/bundle/`. The GitHub Actions workflow `.github/workflows/build-linux.yml` builds the same packages.

**Android (Kotlin / Gradle)** — requires JDK 17 and the Android SDK (compileSdk 35):

~~~bash
cd android
./gradlew assembleRelease
~~~

Release signing is optional: place your own `moonbrowser-release.jks` in `android/` and supply `MOON_STORE_PASS`, `MOON_KEY_PASS` (and optionally `MOON_KEY_ALIAS`) as Gradle properties or environment variables. Without them, the release APK is built unsigned. Use `./gradlew testDebugUnitTest` to run the Android unit tests, and `cargo test` in `windows/src-tauri` to run the desktop tests.

---

## License

MoonBrowser is free and open-source software, released under the [GNU General Public License v3.0](LICENSE) (`GPL-3.0-only`).

Copyright © 2026 birmurat

