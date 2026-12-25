# Frequently Asked Questions

### Why does Windows show *"Windows protected your PC — Unknown publisher"* (SmartScreen)?
MoonBrowser is an independent open-source release by **birmurat** without a paid commercial code-signing certificate, so Windows Defender SmartScreen shows a standard warning on first run.
1. Click **More info**.
2. Confirm the filename is `MoonBrowser_1.1.34_x64-setup.exe` (and optionally verify its SHA-256 hash against `SHA256SUMS.txt`).
3. Click **Run anyway**.

### Why does Android ask to allow unknown apps or show Play Protect?
Because the APK is downloaded directly from GitHub Releases instead of an app store, Android asks you to permit your file manager to install it. Tap **Settings** → enable **Allow from this source** → go back and tap **Install** (and **More details → Install anyway** if Play Protect asks). You can switch the permission back off right after installing.

### Does MoonBrowser collect telemetry or crash reports?
No. There is zero analytics, zero telemetry, zero cloud sync, and zero background services. Session crash recovery saves your open tabs strictly to a local file on your own disk.

### A video call or website login isn't working properly — what should I do?
Click the **Moon Shield** pill in the address bar and toggle **Allow WebRTC** (for video/voice calls) or pause **Moon Shield** just for that specific site. All other websites remain protected.

### How do I make the interface larger or easier to read?
Open **Settings** (gear icon), type `scale` or `contrast` into the settings search box, and adjust **UI Scale (`90%–125%`)** or enable **High-Contrast Dark Mode**.

### Why does Ghost Window show `America/New_York` instead of my local time?
Ghost Windows intentionally spoof timezone to `America/New_York` and locale to `en-US` so websites cannot fingerprint you by comparing your real system timezone against a Tor exit node. Your normal browsing windows continue using your real system timezone.

### Is MoonBrowser open source?
Yes. MoonBrowser is free and open-source software under the [GNU General Public License v3.0](../LICENSE). The full source code, public releases, documentation, and verification reports are published here. See [Building from Source](../README.md#building-from-source).
