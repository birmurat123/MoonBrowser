# MoonBrowser — Safe Auto-Updates & Signed Release Publishing Guide

MoonBrowser uses **Ed25519 cryptographically signed update manifests** (`tauri-plugin-updater` on Windows + lightweight `latest.json` version checker on Android) hosted on **GitHub Releases**.

> **Nothing is published automatically.** Follow the steps below only when you are ready to connect your GitHub repository and publish a release for friends.

---

## 1. Signing Keypair (Already Generated Locally)

A real Ed25519 Minisign keypair was generated outside this repository:

- **Private key (KEEP SECRET — NEVER commit to git)**:
  `%USERPROFILE%\.moonbrowser-signing\moonbrowser-updater.key`
- **Public key (embedded in `windows/src-tauri/tauri.conf.json`)**:
  `%USERPROFILE%\.moonbrowser-signing\moonbrowser-updater.key.pub`

To rotate or generate a fresh password-protected keypair anytime:
```powershell
cd windows
npx tauri signer generate -w "$env:USERPROFILE\.moonbrowser-signing\moonbrowser-updater.key"
```
Then paste the contents of `moonbrowser-updater.key.pub` into `plugins.updater.pubkey` in `windows/src-tauri/tauri.conf.json`.

---

## 2. Connect Your GitHub Repository (One-Time Setup)

Replace `OWNER/MoonBrowser` with your GitHub username and repo name in these 3 places:
1. `windows/src-tauri/tauri.conf.json` → `plugins.updater.endpoints[0]`
2. `windows/src-tauri/src/updater.rs` → `DEFAULT_UPDATE_ENDPOINT`
3. `android/app/src/main/java/com/moonbrowser/android/storage/UpdateChecker.kt` → `DEFAULT_MANIFEST_URL`

Until you replace `OWNER/MoonBrowser`, both apps safely skip background update checks and report *"No GitHub Releases repository is linked yet"* if you tap **Check for Updates**.

---

## 3. Prepare a Signed Release Locally (Does NOT Publish)

Run the helper script from the repo root:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\prepare-release-manifest.ps1 `
  -GitHubRepo "YOUR_USERNAME/MoonBrowser" `
  -Notes "Security fixes and speed improvements."
```

This script:
1. Builds the Windows NSIS installer with `TAURI_SIGNING_PRIVATE_KEY` + `windows/src-tauri/tauri.updater-sign.conf.json` (`createUpdaterArtifacts: true`) to produce both `MoonBrowser_<ver>_x64-setup.exe` and its Ed25519 signature `MoonBrowser_<ver>_x64-setup.exe.sig`.
2. Computes the Android APK SHA-256 hash.
3. Generates a unified **`dist-final/latest.json`** manifest containing:
   - `platforms["windows-x86_64"]` (`url` + Ed25519 `signature`) for Windows `tauri-plugin-updater`
   - `android` (`url` + `sha256`) for Android's in-app **"Check for New Version"** checker.

---

## 4. Publish Manually to GitHub Releases (When Ready)

Create a GitHub Release tagged `v<version>` (e.g. `v1.1.6`) and upload these 3 files from `dist-final\`:
1. `MoonBrowser_<version>_x64-setup.exe`
2. `MoonBrowser-android.apk`
3. `latest.json`

### Security Guarantees
- **Mandatory Ed25519 verification on Windows**: `tauri-plugin-updater` verifies the downloaded NSIS installer against the embedded public key before running it; any unsigned or tampered binary is rejected automatically.
- **HTTPS-only endpoints**: Non-HTTPS update URLs are rejected (except `127.0.0.1` / `localhost` for local testing).
- **Ghost Window / Proxy isolation**: Update checks are strictly blocked inside Ghost Windows and proxy mode so zero non-Tor traffic ever leaves your device.
- **Opt-in startup check**: Startup update checks are **OFF by default**; users can check manually in **Settings → Updates** or enable startup checks if they prefer.

## Current Release: v1.1.35 (Address Bar Suggestions, Reader Mode & Vault Upgrades)

v1.1.35 adds address bar suggestions, upgrades Reader Mode and the Password Vault, adds download retry, lowers idle work, and removes leftover Ghost Window files on Windows. Signed SHA256SUMS.txt and SHA256SUMS.txt.sig are attached to the release as before. See CHANGELOG.md for earlier versions.

## Previous Release: v1.1.34 (Optional SmartScreen, Audio Output Picker & Stream Sound)

v1.1.34 turns Microsoft SmartScreen off unless you ask for it, makes the audio output picker work, lets people watching a stream hear page sound, and fixes live download progress. Signed SHA256SUMS.txt and SHA256SUMS.txt.sig are attached to the release as before. See CHANGELOG.md for v1.1.31 to v1.1.33.

## Previous Release: v1.1.30 (Developer Tools, Faster Uploads & Fixes)

v1.1.30 adds a docked right-side Developer Tools panel (F12), a download-started card under the Downloads button, favicons inside bookmark folders and the overflow menu, faster uploads and background transfers, and a fix for cross-origin browser games. Signed SHA256SUMS.txt and SHA256SUMS.txt.sig are attached to the release as before.

## Previous Release: v1.1.29 (Windows Auto-Updater Hotfix)

v1.1.29 fixes the Windows in-app update: the update helper now runs outside the browser's process tree, waits for MoonBrowser to close, falls back to the interactive setup if the silent install fails, and relaunches MoonBrowser afterward. Because installed v1.1.27/v1.1.28 copies still use the earlier helper, install v1.1.29 once by running MoonBrowser_1.1.29_x64-setup.exe manually; later in-app updates use the fixed helper. Signed SHA256SUMS.txt and SHA256SUMS.txt.sig are attached to the release as before.
