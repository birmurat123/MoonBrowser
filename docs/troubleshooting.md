# Troubleshooting

## Windows 11

### A website blocks playback, login, or video calls
1. Click the **Moon Shield** pill in the address bar.
2. For voice/video calls, toggle **Allow WebRTC** for that site and reload.
3. For broken logins or checkout widgets, pause **Moon Shield** for that site only.

### Ghost Window stays on "Connecting to Tor..."
- Wait 10–20 seconds for the initial Tor bootstrap; MoonBrowser intentionally fails closed and never falls back to your direct connection.
- Check that your network or firewall is not blocking outbound Tor connections.
- If a Tor circuit feels slow, close the Ghost Window (`tor.exe` shuts down cleanly) and open a fresh one with `Ctrl+Shift+G`.

### Local Wi-Fi Sync cannot connect between PC and phone
1. Make sure both devices are on the **same Wi-Fi network** (not guest Wi-Fi with client isolation enabled).
2. Confirm Windows Firewall allows MoonBrowser on your **Private** home network.
3. Make sure you are starting the sync from a **normal window** (Local Wi-Fi Sync is disabled in Ghost Windows).

### Links from other apps don't open in MoonBrowser
1. Upgrade to **v1.1.17** or newer from [Releases](https://github.com/birmurat123/MoonBrowser/releases/latest).
2. Open **Settings → Set as Default** and confirm **MoonBrowser** is set as the default app for `HTTP` and `HTTPS` in Windows 11 Default Apps.

### Upgrading cleanly on Windows
1. Close MoonBrowser before running the new installer.
2. Run the new `MoonBrowser_<version>_x64-setup.exe` — your bookmarks, settings, and encrypted vault are preserved automatically.

## Android

### APK won't install over an older version
- Make sure you downloaded the official APK signed by **birmurat** from [GitHub Releases](https://github.com/birmurat123/MoonBrowser/releases/latest).
- Ensure **Allow from this source** is enabled for your file manager during installation.

### Ghost Tabs say proxy not ready on Android
- Install and start **Orbot** (SOCKS5 on `127.0.0.1:9050`), or set your local SOCKS5 proxy address in **Settings → Proxy**.

## Linux

### AppImage will not launch on Ubuntu 22.04+ / Debian 12+
- Install FUSE 2 (`sudo apt install libfuse2`), or run `./MoonBrowser-1.1.34-x86_64.AppImage --appimage-extract-and-run`, or install the `.deb` package instead.

### Ghost Window says Tor binary not found on Linux
- Install the system `tor` package (`sudo apt install tor`, `sudo dnf install tor`, or `sudo pacman -S tor`), then reopen Ghost Window with `Ctrl+Shift+G`.

### Links from other apps do not open in MoonBrowser on Linux
- Run `xdg-settings set default-web-browser moonbrowser.desktop` and ensure MoonBrowser is installed via `.deb` or launched once from its AppImage path.

## Still Stuck?

Open a [Bug Report](https://github.com/birmurat123/MoonBrowser/issues/new?template=bug_report.md) with your OS version, MoonBrowser version, and steps to reproduce.
