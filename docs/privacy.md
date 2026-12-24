# Privacy & Security Architecture

MoonBrowser is built privacy-first from day one: **no telemetry, no analytics, no cloud accounts, and no background services**.

## Moon Shield (ON by Default)

Moon Shield runs natively inside the browser engine — no third-party extensions required:

- **Ad & Tracker Blocking:** `221,949` built-in filter rules across 15 curated open-source filter lists, compiled into a fast binary cache (`~324 ms` cold load, `100%` score on standard adblock tests). Lists refresh once daily when the browser is open.
- **Cookie Banner Auto-Reject:** Automatically clicks reject/decline on common consent popups or hides persistent cookie banners without heavy DOM observers.
- **Tracking Link & Redirect Cleanup:** Strips tracking query parameters (`utm_*`, click IDs, etc.), unwraps bounce trackers, removes `<a ping=...>` hyperlink auditing, and trims cross-origin `Referer` headers.
- **Fingerprinting Defense:** Per-session + per-site randomized Canvas, WebGL, and Audio signatures, normalized hardware concurrency/memory values, font enumeration defense (`0 / 11` system fonts detected), and third-party Storage Access API blocking.
- **WebRTC IP Leak Protection:** Blocks local and public WebRTC IP leaks by default (`No Leak`). You can allow WebRTC for a single video-call site with one click in the Moon Shield toolbar menu.
- **Global Privacy Control:** Sends `Sec-GPC: 1` automatically.

## Moon SafeGuard & Hardened Defaults

- **Local Phishing & Malware Protection:** Checks navigations against local URLhaus and OpenPhish feeds — your browsing history is never uploaded to any third-party server.
- **Microsoft SmartScreen (Windows, OFF by Default):** An optional extra phishing and malware check in **Settings → Privacy & Shields**. When you turn it on, the addresses you visit are sent to Microsoft, including those opened in Private Tabs. It never runs in Ghost Windows, even when the setting is on.
- **Certificate Revocation Checking:** Performs live OCSP/CRL checks to block revoked TLS certificates before the page loads.
- **HTTPS-Only Mode:** Warns before connecting over unencrypted HTTP and lets you approve specific hosts only when you choose.
- **Sandboxed Downloads:** Sanitizes filenames against path traversal and Unicode BiDi extension-spoofing characters, and prompts before saving dangerous executable or script file types.
- **Strict Isolation:** Blocks web pages from navigating to or loading `file://` URLs, denies website `CLIPBOARD_READ` permission requests, and enforces strict Content Security Policy on internal UI pages.

## What Network Connections Does MoonBrowser Make?

Only the websites you visit, plus optional user-initiated or daily maintenance requests:

1. **Daily open-source filter list updates** (public static filter lists; disabled in Ghost Windows).
2. **On-demand breach checks** — only when you explicitly click **Check Breaches** in the Password Vault (sends only a 5-character SHA-1 hash prefix).
3. **On-demand update checks** — only when you click **Check for Updates** (background startup checks are OFF by default).
4. **Microsoft SmartScreen checks** — Windows only, and only after you turn on the setting (OFF by default; never in Ghost Windows).

Zero crash telemetry, zero usage metrics, and zero advertising identifiers are ever collected or transmitted.
