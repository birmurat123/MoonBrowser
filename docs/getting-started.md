# Getting Started with MoonBrowser

Welcome to **MoonBrowser** — a fast, dark, lightweight privacy browser by **birmurat** for Windows 11, Linux, and Android.

![MoonBrowser Dark New Tab Page](screenshots/moonbrowser-newtab.png)

## First Launch

1. Complete the brief 3-screen setup wizard on Windows or Linux:
   - Pick your favorite dark accent theme.
   - Optionally select up to 5 detected profiles from your previous browser(s) to import bookmarks (with folders), history, saved passwords (into your encrypted local vault), open/pinned tabs, autofill, search engines, and optional cookies — 100% locally with automatic deduplication.
   - Optionally set MoonBrowser as your default browser.
   - You can also run the importer anytime later from **Settings → Import**. On Android, import exported bookmarks (`.html` / `.json` / `.csv`) and passwords (`.csv`) directly from your phone.
2. Start browsing right away — **Moon Shield** is already active out of the box with zero extensions required.

![MoonBrowser Browsing with Moon Shield](screenshots/moonbrowser-browsing.png)

## Key Features at a Glance

- **Moon Shield:** Click the green shield pill in the address bar to view live blocked counts or toggle Shield, WebRTC (for video calls), or Force Dark Mode for a single site.
- **Ghost Window (Tor):** Press `Ctrl+Shift+G` on Windows (or open a Ghost Tab with Orbot on Android) to route traffic and DNS through Tor with a spoofed `America/New_York` (`en-US`) timezone and locale.
- **Local Password Vault & 2FA:** Click the lock icon to save logins, generate strong passwords or passphrases, view live 2FA TOTP codes, check for breaches on demand, or import a CSV. Unlocks with Windows Hello or Android biometrics.
- **Low RAM & Battery:** Background tabs sleep automatically so MoonBrowser stays quiet when idle. Open **Moon Control** (gauge icon) to view live RAM/CPU usage or sleep background tabs manually.
- **Local Wi-Fi Sync:** Pair your Windows PC and Android phone directly over home Wi-Fi using a one-time AES-256-GCM QR code — no cloud account required.

## Windows Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+K` | Quick Search & Command Palette |
| `Ctrl+Shift+G` | Open a Tor Ghost Window |
| `Ctrl+Shift+N` | Open a Private Tab |
| `Ctrl+T` / `Ctrl+W` / `Ctrl+Shift+T` | New tab / Close tab / Reopen last closed tab |
| `Ctrl+Shift+C` | Copy clean link (tracking parameters stripped) |
| `Ctrl+M` | Mute or unmute active tab |
| `Alt+L` | Toggle Cinema Lights-Off Dimmer (when enabled) |
| `Ctrl++` / `Ctrl+-` / `Ctrl+0` | Zoom in / Zoom out / Reset zoom |
| `Ctrl+F` / `Ctrl+H` / `Ctrl+J` | Find in page / History / Downloads |

## Customizing Appearance & Accessibility

Open **Settings** (gear icon, or `Ctrl+,`). Since v1.1.24 it opens as a full page with categories on the left and a search bar on top that filters every setting as you type, and built-in features have their own on/off switch. For example:

- **Theme & Accent Color** (dark presets and custom accent colors)
- **High-Contrast Dark Mode**
- **UI Scale** (`90%`, `100%`, `110%`, or `125%`)
- **Vertical Tabs** and **Split Screen**
- **Interface Language** (12 languages: English, Turkish, Spanish, Japanese, Simplified Chinese, Hindi, German, French, Portuguese, Russian, Korean, Italian)
- **Optional Gaming Hub & AI Hub** (off by default; when enabled they are fixed pages that cannot be moved, closed, or navigated away from)

- **Stackable User Profiles & Custom Profiles (`Settings → Profiles`):** Pick Minimal (default), Gamer, AI Hobbyist, Movie Geek, Developer, or Focus & Reader — or stack multiple profiles at once. Create Custom Profiles bundling features and extensions/mods, or import/export them as JSON. Disabled features use zero resources.
- **Optional Movie Hub (`moon://movies`):** Off by default (auto-enabled by Movie Geek). Picks a fresh daily random movie across 10 genres (120 curated films) and stays locked on the far left like Gaming & AI Hubs.
