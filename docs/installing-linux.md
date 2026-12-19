# Installing MoonBrowser on Linux

MoonBrowser for Linux (x86_64) runs natively on GTK3 + WebKitGTK 4.1 and ships in two formats. The latest Linux build is [v1.1.23](https://github.com/birmurat123/MoonBrowser/releases/tag/v1.1.23) (v1.1.24 ships Windows and Android only):

- **AppImage** (`MoonBrowser-1.1.23-x86_64.AppImage`) — portable single-file executable that works across most Linux distributions.
- **Debian / Ubuntu package** (`moonbrowser_1.1.23_amd64.deb`) — installs system-wide with desktop menu and URL handler integration.

## System Requirements

- **Architecture:** 64-bit Linux (`x86_64` / `amd64`)
- **Runtime:** GTK 3 and WebKitGTK 4.1 (`libwebkit2gtk-4.1-0`, `libgtk-3-0`, `xdg-utils`)
- **Optional (for Ghost Window):** System `tor` package (`sudo apt install tor`)

---

## Option 1: Install via `.deb` (Ubuntu / Debian / Mint / Pop!_OS)

1. Download **`moonbrowser_1.1.23_amd64.deb`** from the [v1.1.23 release](https://github.com/birmurat123/MoonBrowser/releases/tag/v1.1.23).
2. *(Optional)* Verify the SHA-256 checksum against `SHA256SUMS.txt`:
   ```bash
   sha256sum moonbrowser_1.1.23_amd64.deb
   ```
3. Install with `apt` (automatically installs any missing GTK / WebKitGTK dependencies):
   ```bash
   sudo apt update
   sudo apt install ./moonbrowser_1.1.23_amd64.deb
   ```
4. Launch **MoonBrowser** from your application menu or run `moonbrowser` in a terminal.

### Uninstalling the `.deb` Package

```bash
sudo apt remove moonbrowser
```

---

## Option 2: Run the Portable `.AppImage` (Any Linux Distro)

1. Download **`MoonBrowser-1.1.23-x86_64.AppImage`** from the [v1.1.23 release](https://github.com/birmurat123/MoonBrowser/releases/tag/v1.1.23).
2. Make it executable:
   ```bash
   chmod +x MoonBrowser-1.1.23-x86_64.AppImage
   ```
3. Launch it:
   ```bash
   ./MoonBrowser-1.1.23-x86_64.AppImage
   ```

> **Note for Ubuntu 22.04+ / Debian 12+ AppImage users:** If the AppImage asks for FUSE, install `libfuse2` (`sudo apt install libfuse2`), or run with `--appimage-extract-and-run`.

---

## Setting MoonBrowser as Your Default Browser on Linux

You can click **Set as Default** inside **Settings** in MoonBrowser, or run:

```bash
xdg-settings set default-web-browser moonbrowser.desktop
xdg-mime default moonbrowser.desktop x-scheme-handler/http x-scheme-handler/https text/html application/xhtml+xml
```

MoonBrowser automatically registers a user `.desktop` file (`~/.local/share/applications/moonbrowser.desktop`) with `http`, `https`, and `text/html` handlers (including when launched from an AppImage), and clicking links in other apps opens them in a new tab in your running MoonBrowser window.

---

## Enabling Ghost Window (Tor) on Linux

Unlike the Windows installer (which bundles Tor), the Linux build uses your distribution's `tor` binary so it stays small and receives distro security updates:

```bash
# Ubuntu / Debian
sudo apt install tor

# Fedora
sudo dnf install tor

# Arch
sudo pacman -S tor
```

Once `tor` is installed, press **`Ctrl+Shift+G`** in MoonBrowser to open a fail-closed Ghost Window routed through Tor with timezone/locale spoofed to `America/New_York` (`en-US`).

---

## Linux Platform Notes & Current Limitations

- **Ghost Window Tor binary:** Requires the system `tor` package (`sudo apt install tor`) rather than a bundled binary.
- **Password Vault unlock:** Uses your master passphrase with local AES-256-GCM + Argon2id encryption (hardware biometric unlock and platform passkeys are Windows/Android-only).
- **TLS certificate validation:** Uses WebKitGTK / system TLS rather than Windows WinHTTP online OCSP/CRL checks.
- **Page screenshots:** Use your Linux desktop screenshot tool (built-in DevTools full-page screenshot capture is currently Windows-only).
