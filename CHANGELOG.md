# Changelog

All notable changes to **MoonBrowser** are documented in this file.

## [1.1.35] — 2026-12-28

### Added

- **Address Bar Suggestions (Windows, Linux & Android):** While you type, the address bar suggests matching open tabs, bookmarks, and history. Open tabs come first, and Ghost and private windows never suggest history.
- **Reader Mode Upgrades:** Desktop Reader Mode adds Night, Sepia, and Paper themes, line spacing, reading time, a progress bar, and `+` / `-` font-size keys. Android Reader Mode removes menus and footers, adds font and spacing controls, and closes with Esc.
- **Tab Shortcuts & Menus:** `Ctrl+Shift+D` duplicates a tab, `F3`, `Shift+F3`, and `Ctrl+G` move through find-in-page matches, and tab menus can close other tabs or all tabs to the right.
- **Keyboard & Background-Tab Browsing:** Arrow keys and `Enter` move through History, Bookmarks, address suggestions, and New Tab shortcuts. Middle-click and `Ctrl+click` open links in background tabs.
- **Download Retry (Desktop & Android):** Failed or cancelled downloads can be retried, and Android gives duplicate downloads a numbered name.
- **Android Bookmarks:** Bookmarks can be searched, and a long press opens a bookmark or history entry in a new tab.

### Improved

- **Password Vault:** Search includes notes, saved passwords can be shown or hidden, and deleting a login asks for a second click.
- **Profiles & Ghost Windows:** The command palette can open Profiles or reset to Minimal, and a failed Ghost Window connection can be retried.
- **Lower Idle Work:** Background work pauses while idle, background tabs are paused, and the tab strip redraws only when something visible changes.
- **Crash-Safe Saves:** Settings, sessions, bookmarks, history, and the vault are written safely, so an interrupted save cannot leave a broken file.
- **Translations:** Missing settings translations are filled in for all interface languages.

### Fixed

- **Ghost Window Cleanup (Windows):** Closing a Ghost Window now removes its temporary profile after the engine releases it, and leftover folders from closed Ghost Windows are removed at startup.
- **Detached Window Sound (Windows):** A tab moved into its own window now plays sound, including for people watching a stream.
- **Warning Screens:** `Esc` on desktop and Back on Android safely close security and download warnings.

### Security

- **Safer Navigation & Files:** Hidden control characters and SVG data links are blocked, saved files must use a location you choose, and Android asks for a tap before opening phone, mail, or map links.
- **Window & Cookie Isolation (Windows):** Detached windows keep their own engine data, and private, container, and Ghost windows never receive normal-profile cookies.

## [1.1.34] — 2026-12-25

### Added

- **Optional Microsoft SmartScreen (Windows):** A new switch in `Settings → Privacy & Shields` adds Microsoft's phishing and malware checks on top of Moon SafeGuard. It is off by default because it sends the addresses you visit to Microsoft, and it never runs in Ghost Windows. Available in all 12 interface languages.

### Improved

- **WebView2 Privacy Hardening (Windows):** SmartScreen reputation checks, which were always on in earlier versions (including Ghost Windows), are now off unless you turn them on. In addition, Ghost Windows always use strict tracking prevention, and the engine's crash reporter is disabled.

### Fixed

- **Audio Output Picker (Windows):** Choosing a speaker or headset for one tab or for the whole browser now works, and websites cannot see your device names unless you gave them the microphone. Private tabs, Ghost Windows, plain `http` pages, and some embedded players stay on the default device, and MoonBrowser tells you when a choice cannot apply.
- **Sound & Picture in Streams (Windows):** People watching a MoonBrowser window through Discord and similar apps can now hear page sound, and the picture keeps moving when other windows fully cover MoonBrowser during a stream or call.
- **Gap in Page Protection (Windows):** Changing a privacy setting briefly removed the page protection script, so a page opened at that moment could start without fingerprinting protection. The old script now stays until the new one is in place.
- **Download Progress (Windows & Linux):** Active downloads now show live progress, and finished downloads are marked as complete.
- **Duplicate Downloads Popup (Windows):** The built-in WebView2 downloads flyout no longer appears next to MoonBrowser's own download card.
- **Shields Panel:** The safety line now lists the protections that are actually on instead of always naming Microsoft SmartScreen.

## [1.1.33] — 2026-12-23

### Security

- **Hardened Middle-Click Tabs (Windows & Linux):** Middle-clicking a link uses a secret token unique to each tab, and each real middle-button press can open at most one tab, so web pages can no longer forge these requests.
- **User-Gesture Password Autofill (Windows, Linux & Android):** Saved logins fill only after you click, tap, focus, or type in a login field, never silently on page load. Private/Ghost tabs are never autofilled.
- **Stronger Popup Blocking (Windows & Linux):** Popups started by page scripts without a user gesture are blocked when "Block Popups & Popunders" is on.
- **256-bit Mutual-Auth LAN Sync (Android):** LAN Sync now uses a random 256-bit pairing key instead of a short PIN, and both devices prove they know the key before any data is sent. Both devices need this version to sync.
- **Private/Ghost Cookie Isolation (Android):** On devices whose WebView cannot separate private profiles, cookies from Private/Ghost tabs are wiped when the last private tab closes, and normal-tab cookies are restored.

### Added

- **Save-Password Prompt (Linux):** Linux now offers to save passwords after you sign in, as Windows does.

### Fixed

- **Favicon Cleanup (Windows & Linux):** Clearing browsing history now also deletes cached site icons, including downloads that were still finishing.

## [1.1.32] — 2026-12-23

### Added (Android, optional and off by default)

- **Account-Free LAN Sync:** Sync bookmarks, open tabs, and settings between devices on the same Wi-Fi with encrypted transfers. Passwords are never synced.
- **Userscript Install from URL & Presets:** Install a userscript from an HTTPS `.user.js` link, and install or remove built-in presets with one tap.
- **Touch Drag-to-Reorder Tabs:** Press and drag a tab in the tab switcher to move it.
- **Per-Site Zoom:** Set a remembered page zoom from `50%` to `200%` for each site.

### Improved

- **Resource Savings (Windows):** Pages pause drawing while the window is fully covered by other windows, and disk saves while opening sites are batched.
- **Offline Error Pages (Android):** Pages that cannot load now show a high-contrast dark error page.

### Fixed

- **Container-Tab Privacy & Proxy (Windows):** Container tabs now inherit the same WebRTC leak protection, third-party cookie blocking, VPN/proxy, and custom DNS settings as normal tabs. If a container's storage folder stays locked, the tab falls back to a separate isolated profile instead of the normal profile.
- **Missing Tabs (Windows):** The tab strip scrolls to new tabs and supports mouse-wheel scrolling. Fixed swallowed middle-clicks inside embedded frames, lost tabs when a page redraws a link mid-click, and blank popups from container tabs.

## [1.1.31] — 2026-12-22 (Android)

### Added (all optional, off by default)

- **Bottom Toolbar:** Move the address bar and navigation buttons to the bottom of the screen, and choose which buttons appear.
- **Background Playback:** Keep audio and video playing when you switch apps or lock the screen.
- **Keep Links in Browser & Hide "Open in App" Banners:** Stop websites from handing links off to other apps, and hide banners that ask you to open their app.
- **Tab Groups, Pinning & Reordering:** Organize tabs into named groups, pin important tabs, and reorder them in the tab switcher.
- **One-Tap Page Translation:** Translate the current page with one tap.
- **Bookmark & Settings Backup:** Export bookmarks as HTML or a full backup as JSON, and import either later. Passwords and vault data are never included.
- **Per-Site Controls:** Set Notifications, JavaScript, Autoplay, and Force Dark for each site.
- **Userscripts Manager, Page Media Saver, Multiple Profiles & Mobile DevTools:** Also adds Reader Mode themes and font size controls.

### Fixed

- **Crash When Returning to the App:** Fixed a crash that could happen when reopening MoonBrowser after Android closed it in the background. Your tabs are restored.
- **Settings Freeze:** Fixed a freeze that could happen after changing an option while the proxy was off.
- **Online Translation in Private and Ghost Tabs:** Online page translation is now blocked there, so page text is never sent to a translation service.
- **Tab Switcher Layout:** The Sleep, Ghost, Private, and + Tab buttons are no longer cut off at the edge of the screen.

## [1.1.30] â�— 2026-12-22

### Added

- **Docked Developer Tools:** A new right-side Developer Tools panel opens with F12 (or Inspect / Console from the right-click menu) and docks beside the page. It includes Elements (DOM tree, styles, computed styles and attributes), Console (with error and warning badges and a command line), Network and Storage views, powered by the native WebView2 DevTools protocol bridge. Available in all 12 interface languages.
- **Download Started Card:** When a download begins, a small card now appears under the Downloads button showing the file name and progress, so you can see the download started without opening the downloads panel.

### Improved

- **Bookmark Folder & Overflow Favicons:** Bookmarks inside folders and in the bookmarks bar overflow menu now show their site favicons, loaded live and from the local disk cache, with a letter fallback when no icon is available.
- **Faster Uploads & Background Transfers:** File uploads are up to 6.7x faster because large upload bodies are no longer copied through the request filter on every chunk. Tabs with active uploads or downloads are no longer suspended in the background, and the JavaScript heap limit is raised to 512 MB for heavy web apps. Ghost Windows keep full request filtering for Tor fail-closed protection.

### Fixed

- **Cross-Origin Browser Games:** Fixed web games and embedded frames from other origins that could stop working when the browser tried to read a cross-origin frame window.

## [1.1.29] â�— 2026-12-21

### Fixed

- **Windows Auto-Updater Hotfix:** The in-app **Update and Restart** on Windows could close the browser without installing the update or reopening it, because the update helper ran inside MoonBrowser's own process tree and ended when the browser exited. The helper now starts outside that process tree (through the Windows WMI service, with a job breakaway fallback), logs each step to %TEMP%\moonbrowser-updater.log, waits for MoonBrowser to exit and release moonbrowser.exe, checks the silent installer result and falls back to the interactive setup if it fails, and always relaunches MoonBrowser afterward. Ed25519 and SHA-256 update verification are unchanged. All v1.1.28 features and benchmark results are included.

## [1.1.28] — 2026-12-21

### Added

- **Major Memory & Efficiency Upgrade:** Native Windows 11 Efficiency Mode for background WebView2 processes, fast lossless background tab suspension (`TrySuspend`), bounded Tokio runtime (`47` → `21` idle threads), and leaner engine defaults — cutting active 4-tab Working Set RAM **5.9x** (`490.07 MB` → `83.01 MB`), minimized 4-tab RAM **15.6x** (`429.37 MB` → `27.53 MB`), and idle `moon://newtab` RAM **19.4x** (`349.50 MB` → `17.98 MB`), with faster startup (`364 ms` → `330 ms`).
- **Smart Bookmarks, Local Favicons & Speed Dial Sync:** Full-page `moon://bookmarks` Manager (`Ctrl+Shift+O`) with drag-and-drop folders, one-click Auto-Organize, 100% local visit usage `%` badges, interactive unused-bookmark cleanup, privacy-first direct-origin local favicons (SSRF-hardened, raster-validated, 7-day cache, disabled in Ghost Windows), and automatic Speed Dial population on bookmark import.
- **Opt-In Custom DNS (DoH) & VPN/Proxy Routing:** Strictly off by default in `Settings → Privacy & Shields`. Supports Cloudflare, Quad9, Mullvad, AdGuard, validated custom HTTPS DoH endpoints, local VPN/Tor SOCKS5 bridges, and custom proxies with bypass lists and one-click IP/DNS leak check.

### Fixed

- **Tab-Strip Reliability:** Newly opened background tabs on heavy pages stay visible immediately without getting overwritten by stale snapshots.

### Verified

- **Tests & CI:** `118` Rust unit/integration tests PASS (`0` failed, `1` ignored; `0` release compiler warnings), all 12 locales verified (`0` missing keys, `0` clipped elements), live multi-tab smoke test PASS (tab suspend/resume, WebGL2, MP4 playback, `moon://bookmarks`, `moon://settings`), security/opt-in audit PASS, Android signed `assembleRelease` (`versionCode = 30`) PASS, Linux x86_64 `Xvfb 1280×800` headless GUI test PASS, and Ed25519 signature + SHA-256 checksums verified on all release assets.

## [1.1.27] — 2026-12-20

### Added

- **One-Click Silent Verified Auto-Updater:** Check and install updates directly from `Settings → About` with fail-closed Ed25519 + SHA-256 verification on Windows and Linux (startup background update check removed).
- **Dark Reader Mode & Per-Tab Media Popover:** Distraction-free dark reading mode with font/width controls, plus per-tab volume slider, mute, and Picture-in-Picture controls.
- **Custom Filter Lists & Visual Element Picker:** Subscribe to custom HTTPS filter lists (with SSRF and redirect protection) and hide unwanted page elements visually (hardened against CSS selector injection).
- **Workspaces, Collapsible Tab Groups & Container Tabs:** Group tabs into auto-sleeping Workspaces, collapsible color-coded Tab Groups, and isolated Container Tabs.
- **Userscripts (`.user.js`) on Desktop & Android:** Run local userscripts with filename traversal guards, a 100-script cap, lazy in-memory caching, and zero disk I/O in Ghost Windows.
- **Opt-In LAN Sync Peer Discovery & Android Ghost Tab Status:** Optional "Remember paired device" toggle (off by default) with HMAC-SHA256-authenticated UDP discovery active only while the Local Wi-Fi Sync panel is open, plus an expandable Android Ghost Tab Privacy Status bar with one-tap leak check.
- **Reproducible Benchmark Script:** Added `scripts/run-benchmarks.ps1` for isolated cold/warm start and 1-tab idle RAM/CPU measurements.

### Security, Localization & Performance

- **Vault & Download Hardening:** Upgraded Vault master keys to auto-zeroizing memory, wiped decrypted payloads/buffers on lock and drop, unified strict download filename sanitization (blocking traversal, BiDi/RLO spoofing, and reserved names), and added Android `FLAG_SECURE` + dedicated Ghost profile teardown.
- **100% 12-Language Parity & UI Polish:** Fixed address-bar focus-ring alignment, fixed updater string encoding, and localized all toasts and new UI strings across all 11 non-English locales (557 keys each, 0 missing).
- **Startup & Idle Memory Optimization:** Deferred non-essential startup filter-list network fetches, reduced hot-path adblock/privacy allocations, and trimmed 1-tab idle RAM to ~210–212 MB with 0% idle CPU.

### Verified

- **Tests & CI:** 106/106 Rust unit tests PASS (0 compiler warnings), Android `testDebugUnitTest` & signed `assembleRelease` (`versionCode = 29`) PASS, Linux x86_64 `Xvfb 1280×800` headless GUI test PASS.
- **Downloads:** Windows 11 (`MoonBrowser_1.1.27_x64-setup.exe`, 5.85 MB), Linux (`moonbrowser_1.1.27_amd64.deb`, 4.31 MB and `MoonBrowser-1.1.27-x86_64.AppImage`, 143.98 MB), and Android (`MoonBrowser-1.1.27-android.apk`, 3.58 MB), with Ed25519-signed `SHA256SUMS.txt`.
## [1.1.26] — 2026-12-20

### Changed

- **Single-Row Bookmarks Bar with Overflow Menu:** The bookmarks bar stays on one tidy row with custom folder icons and clean truncation. When bookmarks overflow, a **»** arrow opens a dark drop-down of the remaining bookmarks where folders expand in place; bar folders open matching dark drop-down menus with nested submenus.
- **Roomier Dark Right-Click Menus:** The small built-in page menu is replaced by full-size dark context menus with shortcut hints and dividers for pages, selections, links, images, tabs, bookmarks and text fields.

### Added

- **Page Menu Actions:** **Save as PDF**, **Create QR Code** (generated locally, with Copy and Save PNG), **Copy clean link**, **Translate page**, **View page source**, **Inspect element** and **Console**, alongside **Save as**, **Print**, **Add to bookmarks** and **Full screen**.
- **Selection Menu Actions:** **Search**, **Search in new window**, **Search in Ghost Window**, **Translate selection**, **Go to web address** and **Copy link to highlight**.
- **Open Middle-Clicked Links in Background:** New setting under `Settings → Tabs & Navigation`, on by default, so middle-clicked links and bookmarks open in background tabs while you stay on the current page.

### Verified

- **Tests & CI:** 84/84 Rust unit tests PASS, frontend syntax checks PASS, Linux x86_64 `Xvfb 1280×800` headless GUI test PASS, Android `versionCode = 28` release APK verified.
- **Downloads:** Windows 11 (`MoonBrowser_1.1.26_x64-setup.exe`, 5.74 MB), Linux (`moonbrowser_1.1.26_amd64.deb`, 4.17 MB and `MoonBrowser-1.1.26-x86_64.AppImage`, 143.84 MB), and Android (`MoonBrowser-1.1.26-android.apk`, 3.55 MB), with Ed25519-signed `SHA256SUMS.txt`.
## [1.1.25] — 2026-12-20

### Added
- **Stackable User Profiles (`Settings → Profiles`):** Choose **Minimal** (default, everything extra off), **Gamer**, **AI Hobbyist**, **Movie Geek**, **Developer**, or **Focus & Reader**, or stack multiple profiles at once (union of features + tightest active RAM budget). Every feature can still be toggled individually, and anything turned off uses zero resources.
- **Custom Profiles & Modding:** Create custom profiles combining built-in features, hubs, RAM budgets, and installed extensions/mods (toggling a custom profile automatically enables/disables its bundled extensions), with **Import / Export Profile JSON**.
- **6 Zero-Overhead Profile Tools:** **Cinema Lights-Off Dimmer (`Alt+L`)**, **Per-Tab Audio Boost (`100%–200%`)**, **Game Audio Focus** (auto-mutes background tabs), **Dark Reader Mode**, **Dark JSON Formatter**, and **Copy Page as Markdown** — strictly gated in Rust and JS so disabled tools inject zero scripts and use zero RAM/CPU.
- **Optional Movie Hub (`moon://movies`):** Off by default, auto-enabled by **Movie Geek**, blocked in Ghost Windows, and locked on the far left like Gaming & AI Hubs. Picks a fresh daily random movie across 10 genres (120 curated films) with **Shuffle Picks**, **Watch Trailer**, and **Where to Watch** opening in normal tabs.

### Verified
- **Tests & CI:** 83/83 Rust unit tests PASS, 12-language locale/syntax checks PASS, Linux x86_64 `Xvfb 1280×800` headless GUI test PASS, Android `versionCode = 27` release APK verified.
- **Downloads:** Windows 11 (`MoonBrowser_1.1.25_x64-setup.exe`, 5.71 MB), Linux (`moonbrowser_1.1.25_amd64.deb`, 4.15 MB and `MoonBrowser-1.1.25-x86_64.AppImage`, 143.82 MB), and Android (`MoonBrowser-1.1.25-android.apk`, 3.55 MB), with Ed25519-signed `SHA256SUMS.txt`.
## [1.1.24] — 2026-12-20
- **Full-Page Settings With Search (Windows):** Settings is now a full page (`moon://settings`, `Ctrl+,`) with 10 categories on the left and a search bar on top that filters every setting as you type. Changes save automatically.
- **On/Off Switch for Every Feature:** Built-in features such as the popunder blocker, Moon SafeGuard, video ad blocking, video picture-in-picture, password autofill, the memory budget, tab audio indicators, compact tabs, animations and each toolbar button can be turned on or off in Settings.
- **Optional Gaming Hub & AI Hub as Fixed Pages:** Both hubs are off by default and use no resources until enabled. When enabled they are pinned to the left of the tab bar and cannot be moved, dragged out, closed or navigated away from; opening a link or typing an address on a hub opens a new tab instead. They stay blocked in Ghost Windows.
- **12 Interface Languages:** English, Turkish, Spanish, Japanese, Simplified Chinese, Hindi, German, French, Portuguese, Russian, Korean and Italian, switchable in Settings. Each language loads only when selected.
- **Default 1 GB Memory Budget & Lower Idle Overhead:** Least recently used background tabs sleep automatically, so 10 busy tabs settle at about `765 MB`. 1-tab idle is about `240 MB` private RAM at `0.00%` CPU.
- **Audio Output Selector (Windows):** Choose the speaker or headphone device for all of MoonBrowser, or per tab.
- **Popunder Blocker:** Stops click-triggered popunder ads and click hijacks while sign-in popups keep working.
- **Signed Release Checksums:** `SHA256SUMS.txt` is signed with Ed25519 (`SHA256SUMS.txt.sig`), and the updater rejects unsigned or altered checksum files.
- **Security Hardening:** Stronger Ghost Window isolation, stricter settings import, extension path and bookmark import limits, and safer Android bookmark import.
- **Also:** bookmark folders as drop-down menus with a bookmark manager and HTML/JSON import and export, a download folder choice (Windows), New Tab customization, tab reordering by dragging (Windows), on-device page translation from the right-click menu, and a What's New page after each update.
- **Downloads:** Windows 11 (`MoonBrowser_1.1.24_x64-setup.exe`, 5.67 MB), Linux (`moonbrowser_1.1.24_amd64.deb`, 4.09 MB and `MoonBrowser-1.1.24-x86_64.AppImage`, 143.77 MB), and Android (`MoonBrowser-1.1.24-android.apk`, 3.55 MB), with Ed25519-signed `SHA256SUMS.txt`.

## [1.1.23] — 2026-12-18
- **Auto-Update With 3 Choices (Windows, Linux, Android):** One quiet check per launch (never in a Ghost Window) plus a **Check for Updates** button. The prompt offers **Update now**, **Skip this version** or **Ask again next time**. Downloads are limited to this project's GitHub releases, checked against `SHA256SUMS.txt` and deleted if the checksum does not match. Windows runs the verified installer, Linux replaces the AppImage in place or installs the `.deb`, Android opens the system installer.
- **"Continue with Google" Sign-In Fixed:** Sign-in popups now stay connected to the page that opened them and share its cookies, so choosing an account finishes the login. Popups opened from a Ghost Window or private tab stay private.
- **Quick-Access Downloads Panel:** Live progress, sizes, status (completed, failed, cancelled, missing), **Open file**, **Show in folder**, **Copy download URL**, **Remove** and **Clear completed**. Recent history is kept locally; Ghost and private downloads are never saved.
- **New Tab Focuses the Address Bar:** Start typing a URL or search immediately (Android also opens the keyboard).
- **Security Hardening:** Web pages can no longer launch system protocol handlers, internal commands accept only safe inputs, Android file sharing is limited to two private folders, and the new updater refuses any file it cannot verify.

## [1.1.22] — 2026-12-16
- **Linux Video Crash Fix & Full H.264/VP9 Playback (WebKitGTK 4.1):** Fixed a `SIGSEGV` inside WebKitGTK `AcceleratedBackingStore` triggered on video pages (including YouTube) when DMA-BUF rendering was forced off on hardware GPUs. MoonBrowser now keeps DMA-BUF hardware acceleration enabled whenever a GPU device is available and disables DMA-BUF + compositing together only on software GL / headless environments, guards missing-codec permission requests and WebProcess termination cleanly, adds GStreamer dependencies/recommends (`gstreamer1.0-plugins-good`, `gstreamer1.0-gl`, `gstreamer1.0-plugins-bad`, `gstreamer1.0-libav`) to the `.deb`, and bundles GStreamer media plugins directly inside the `.AppImage`. Verified 60+ seconds of simultaneous 1080p H.264 MP4 + 1080p VP9 WebM playback with `0` dropped frames and working fullscreen.
- **Full Native Ad & Tracker Blocking on Linux (WebKitGTK `UserContentFilterStore`):** Replaced the lightweight Linux JS shim with native WebKitGTK content blocker rules compiled directly from all 14 built-in filter lists (~158k compiled rules cached on disk and memory-mapped on startup, `364.8 MB` 1-tab PSS and `0.06%` idle CPU) covering subresources, scripts, images, iframes, XHR/fetch, WebSockets, Web Workers, and pre-paint cosmetic hiding.
- **100% Ad & Tracker Coverage Across Windows, Linux & Android:** Expanded shared built-in starter rules (including third-party TikTok/social ad hosts, OEM/device telemetry, error trackers, and first-party ad script tests) so **Windows 11**, **Linux**, and **Android** (`versionCode = 24`) all ship in sync at **v1.1.22** with `100%` (`130/130`) ad-blocking coverage.

## [1.1.21] — 2026-12-16
- **True Borderless Fullscreen Video & F11 (Windows 11):** Entering HTML5 fullscreen (video players, `element.requestFullscreen`) or pressing `F11` now hides all browser chrome (tab strip, address/toolbar, side panels, title bar), expands the active tab WebView edge-to-edge across the entire monitor (`rcMonitor`, covering the Windows taskbar on both primary and secondary monitors, with zero frame margin), and hides inactive/split tabs. Exiting via `Esc`, page exit, `F11`, tab switch, or closing the tab restores the exact previous window state (maximized or normal bounds) and UI.
- **True Fullscreen on Linux (WebKitGTK 4.1):** Wired `enter-fullscreen` / `leave-fullscreen` and `F11` / `Esc` to `gtk_window.fullscreen()` / `unfullscreen()` with chrome hiding, full-window overlay sizing for the active tab only, and exact maximized/normal state restoration.
- **Immersive Fullscreen Video on Android:** Added `WebChromeClient.onShowCustomView` / `onHideCustomView` fullscreen video overlay with hidden system bars (`WindowInsetsControllerCompat`), automatic sensor/landscape rotation, Back-button exit, and clean restoration on exit (`MoonBrowser-1.1.21-android.apk`, `versionCode = 23`).

## [1.1.20] — 2026-12-16
- **Linux Window Visibility & GTK Layout Fix:** Fixed an issue on Linux (Ubuntu / X11 / Xvfb / AppImage) where the process stayed alive without showing a visible window. Added `WEBKIT_DISABLE_DMABUF_RENDERER=1` default guard (preventing blank WebKitGTK surfaces under software GL, Xvfb, NVIDIA, and AppImage), switched Linux multi-tab positioning to `gtk::Overlay::connect_get_child_position` with zero re-entrant `RefCell` borrows, ensured explicit `show()` / `present()` on startup with idle, first-load, and 2-second fallback guards, sized Linux windows cleanly to `1240×760`, and silenced AT-SPI bus warnings when no accessibility bus is running.
- **Automated Headless Linux GUI Verification:** Added a `1280×800` `xvfb-run` runtime test with `ffmpeg` screenshot capture and non-uniform pixel verification to the Linux CI build; verified live rendering of the custom title bar, tab strip, toolbar, and loaded `https://example.com/` page (`docs/screenshots/linux.png`).
- **Unified v1.1.20 Release:** Rebuilt Windows 11 (`MoonBrowser_1.1.20_x64-setup.exe`, `5.49 MB`), Linux (`moonbrowser_1.1.20_amd64.deb`, `3.95 MB` + `MoonBrowser-1.1.20-x86_64.AppImage`, `78.61 MB`), and Android (`MoonBrowser-1.1.20-android.apk`, `3.42 MB`, `versionCode = 22`).

## [1.1.19] — 2026-12-16
- **One-Click Multi-Browser Local Import (Windows & Linux):** Available in both first-run onboarding and **Settings → Import**. Automatically detects installed browser profiles on your machine and lets you import bookmarks (preserving folders, grouped by source), browsing history, saved passwords (decrypted locally and saved directly into your encrypted MoonBrowser Vault), open/pinned tabs (opened sleeping for zero extra RAM), autofill entries, search engines, and optional cookies (default OFF) from up to 5 profiles at once — 100% locally with zero network calls.
- **Smart Deduplication & Protected-Password Fallback:** Re-importing or merging multiple profiles deduplicates bookmarks, history, tabs, and logins automatically (newest password wins on conflict). When an app-bound password store cannot be read directly, MoonBrowser imports all other selected data and offers a one-click export shortcut plus drag-and-drop CSV vault import.
- **Zero Idle Footprint:** Uses the OS-provided SQLite library loaded lazily only while the Import screen is open (unloaded immediately afterward, adding just `+62 KB` to the Windows installer), copies locked source files read-only to a wiped private temp directory, and zeroizes all secret buffers immediately.
- **Android Bookmark CSV Support:** Expanded local bookmark import on Android (`MoonBrowser-1.1.19-android.apk`, `versionCode = 21`) to support `.csv` alongside `.html` and `.json`.

## [1.1.18] — 2026-12-16
- **Linux Support (`.AppImage` & `.deb`):** Ported MoonBrowser to Linux (x86_64) using GTK3 + WebKitGTK 4.1 with native multi-tab hosting, single-instance Unix-socket link forwarding, `xdg-settings` + `.desktop` default-browser integration, Moon Shield tracker/ad/fingerprinting/cookie-banner protection, fail-closed Tor Ghost Window (`America/New_York` / `en-US` timezone & locale), local encrypted Password Vault (AES-256-GCM + Argon2id + 2FA TOTP), Local Wi-Fi QR Sync, `/proc` Moon Control RAM/CPU monitor, dark themes, and automatic background tab sleep.
- **Unified v1.1.18 Release:** Rebuilt Windows 11 installer (`MoonBrowser_1.1.18_x64-setup.exe`) and Android APK (`MoonBrowser-1.1.18-android.apk`, `versionCode = 20`) alongside Linux so all three platforms stay in sync.

## [1.1.17] — 2026-12-16
- **External Link Opening Fixed:** Opening links from other apps (`https://`, `http://`, `file://`, and local `.html`/`.htm` files) now forwards cleanly to the already-running MoonBrowser window in a new active tab and brings the window to the front.
- **Cold-Start Link Opening:** Launching MoonBrowser from an external link while closed opens directly to that link in the first tab instead of the new-tab page.
- **Ghost Isolation Preserved:** Tor Ghost Windows continue running in separate isolated processes alongside normal windows.

## [1.1.16] — 2026-12-16
- **Windows 11 Default Browser Detection Fixed:** Uses the Windows `IApplicationAssociationRegistration::QueryCurrentDefault` API (with `UserChoiceLatest\ProgId` and legacy `UserChoice` fallbacks) so the "Make MoonBrowser your default browser" bar stays hidden when MoonBrowser is already your default browser.
- **Zero-Flash Startup Check:** Eagerly checks default-browser status before first paint and refreshes on window focus after changing Windows Default Apps.

## [1.1.15] — 2026-12-16
- **Ghost Window Timezone & Locale Spoof:** Ghost Windows (Windows) and Ghost Tabs (Android) now spoof timezone to `America/New_York` and locale to `en-US` across `Intl.DateTimeFormat`, `Date`, `navigator.language(s)`, iframes, Web Workers, and `Accept-Language` headers so websites cannot correlate your real timezone with a Tor exit node.
- **Normal Mode Untouched:** Normal browsing windows continue using your real system timezone.

## [1.1.14] — 2026-12-16
- **Release Hygiene & Publisher Unification:** Unified publisher, installer metadata, Android release signing certificate, and documentation under **birmurat** with stripped release binaries and clean distribution packaging.

## [1.1.13] — 2026-12-16
- **100% HTML5 Capabilities Compatibility:** Refined canvas anti-fingerprinting to skip tiny zero-entropy capability probes while keeping real multi-color canvas fingerprinting 100% randomized (`76/76` on GPUScore Web 4.0).

## [1.1.12] — 2026-12-15
- **Local Wi-Fi QR Sync (PC ↔ Phone):** End-to-end encrypted (`AES-256-GCM`) ephemeral LAN sync for bookmarks, open tabs, and unlocked vault entries — zero cloud accounts, automatic port shutdown after sync.
- **Documentation & Full Regression Pass:** Added setup guides, screenshots, and full privacy, security, speed, and memory verification (`0` dependency vulnerabilities).

## [1.1.11] — 2026-12-14
- **Security Hardening:** Tightened internal CSP and IPC permissions, added native origin verification for vault autofill, hardened download filename sanitization and dangerous-file warnings, blocked web-origin `file://` access, denied website clipboard-read requests with 30-second sensitive clipboard auto-clear, and updated dependencies to `0` known advisories.

## [1.1.10] — 2026-12-14
- **Password Vault Upgrades:** Added built-in RFC 6238 2FA TOTP codes, persistent on-demand k-anonymity breach alerts, weak/reused password indicators, password & passphrase generator with entropy meter, direct CSV import, and native Windows Hello WebAuthn passkeys.

## [1.1.9] — 2026-12-13
- **UI Polish & Accessibility:** Uniform `15×15` SVG toolbar icons, 120 fps GPU-composited transitions, searchable Settings on Windows and Android, keyboard & screen-reader improvements, High-Contrast Dark Mode, and UI Scale (`90%–125%`).

## [1.1.8] — 2026-12-12
- **Cold-Start & Idle Efficiency:** Binary filter-list cache for sub-second startup, automatic background tab suspension (`0.05%` 10-tab idle CPU), and compact native Android APK (`~3.4 MB`).

## [1.1.7] — 2026-12-11
- **Local Crash Safety:** Dirty-checked 30-second atomic session autosave (zero disk writes when idle, skips Ghost and Private tabs), crash-recovery restore bar, and native renderer hang/crash recovery.

## [1.1.6] — 2026-12-10
- **Signed Auto-Updates:** Ed25519 cryptographically verified update support on Windows and lightweight version checking on Android (HTTPS-only, disabled in Ghost mode, opt-in on startup).

## [1.1.5] — 2026-12-09
- **First-Run Onboarding & Per-User Installer:** 3-screen dark setup wizard, local bookmark/CSV importer, and per-user Windows 11 NSIS installer with clean uninstall (no admin required).

## [1.1.4] — 2026-12-08
- **Moon SafeGuard:** Local phishing and malware checks (URLhaus + OpenPhish, zero history uploads), live OCSP/CRL revoked-certificate blocking, HTTPS-Only mode, and dangerous-download warnings.

## [1.1.3] — 2026-12-07
- **Ghost Window (Built-in Tor):** Fail-closed Tor routing on Windows with zero IP, DNS, or WebRTC leaks and automatic Tor shutdown on window close.

## [1.1.0] — 2026-12-05
- **MoonBrowser 1.1 Architecture:** Consolidated document-start privacy engine (Moon Shield), 221,949 built-in filter rules, fingerprinting protection, cookie banner auto-reject, Moon Control resource monitor, Split Screen, Vertical Tabs, Command Palette (`Ctrl+K`), and Android 14+ companion app.

## [1.0.0] — 2026-12-01
- **Initial Release:** Lightweight dark browser for Windows 11 and Android with built-in adblocking, private tabs, and local encrypted password storage.
