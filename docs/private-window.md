# Private & Ghost Window (Built-in Tor)

MoonBrowser offers two privacy modes so you can pick the level of isolation you need:

1. **Private Tab (`Ctrl+Shift+N`):** Isolated in-memory session with no saved history or persistent cookies.
2. **Ghost Window (`Ctrl+Shift+G` on Windows / Ghost Tab on Android):** Full Tor-routed browsing in an isolated purple-framed window.

## How Ghost Window Works on Windows

1. Press **`Ctrl+Shift+G`** (or open the menu and click **New Ghost Window (Tor)**).
2. MoonBrowser launches a separate Ghost Window process with a fresh temporary profile and starts the bundled Tor daemon locally.
3. **Fail-Closed Protection:** All web requests and DNS lookups are blocked until Tor reaches 100% bootstrap (~10–15 seconds). If Tor cannot connect, no traffic ever falls back to your direct ISP connection.
4. **Zero-Leak Routing:**
   - All HTTP/HTTPS traffic and DNS resolution route through Tor SOCKS5.
   - WebRTC non-proxied UDP and ICE candidates are blocked so your real IP is never revealed.
   - Prefetch, preconnect, prerender, DoH, and background networking are disabled.
   - Update checks and Local Wi-Fi Sync are disabled inside Ghost Windows.
   - Microsoft SmartScreen stays off inside Ghost Windows, even if you turned it on for normal windows.
5. **Timezone & Locale Spoofing:**
   - Ghost Windows spoof timezone to **`America/New_York`** and locale to **`en-US`** (across `Intl.DateTimeFormat`, `Date`, `navigator.language(s)`, iframes, Web Workers, and `Accept-Language`) so websites cannot correlate your real local clock with Tor exits.
   - Your normal browsing windows remain untouched on your real system timezone.
6. **Clean Teardown:** Closing the Ghost Window immediately stops Tor (`0` lingering background processes) and wipes the temporary session directory.

## How Ghost Tabs Work on Android

1. Install and start **Orbot** (or configure a local SOCKS5 proxy at `127.0.0.1:9050` in **Settings → Proxy**).
2. Open a **Ghost Tab** from the tab switcher.
3. Ghost Tabs fail closed if the proxy is not reachable, block WebRTC leaks, and spoof timezone/locale to **`America/New_York`** (`en-US`).

## How Ghost Window Works on Linux

1. Install your distribution's `tor` package (for example, `sudo apt install tor`).
2. Press **`Ctrl+Shift+G`** in MoonBrowser to launch an isolated Ghost Window.
3. MoonBrowser starts a temporary Tor client on an ephemeral local SOCKS5 port, configures an ephemeral WebKitGTK context routed fail-closed through Tor, forces `TZ=America/New_York` and `en_US` locale for the Ghost process only, and stops Tor automatically when the Ghost Window closes.
