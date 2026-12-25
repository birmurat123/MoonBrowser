# Installing MoonBrowser on Windows 11

MoonBrowser installs per-user on Windows 11 (x64) with no administrator password required and no background services.

## System Requirements

- **OS:** Windows 11 (64-bit / x64)
- **Runtime:** Built-in Windows 11 WebView2 Runtime (pre-installed on Windows 11)
- **Disk space:** ~15 MB installed

## Step-by-Step Installation

1. Download **`MoonBrowser_1.1.34_x64-setup.exe`** from the [Latest Release](https://github.com/birmurat123/MoonBrowser/releases/latest).
2. *(Optional)* Verify the SHA-256 checksum against `SHA256SUMS.txt` from the release page (since v1.1.30 it is signed with Ed25519; see [BUILD-PROVENANCE.md](../BUILD-PROVENANCE.md)):
   ```powershell
   Get-FileHash .\MoonBrowser_1.1.34_x64-setup.exe -Algorithm SHA256
   ```
3. Close any older running copy of MoonBrowser before upgrading.
4. Double-click `MoonBrowser_1.1.34_x64-setup.exe`.
5. If Windows Defender SmartScreen displays **"Windows protected your PC — Unknown publisher"**:
   - Click **More info**.
   - Confirm the app filename is `MoonBrowser_1.1.34_x64-setup.exe`.
   - Click **Run anyway**.
6. Complete the quick per-user setup wizard.

> **Why does SmartScreen appear?** MoonBrowser is an independent open-source release by **birmurat** without a paid commercial code-signing certificate. Windows displays SmartScreen for new unsigned executables until they build reputation.

## Silent Install & Upgrade

For scripted installs or upgrades:

```powershell
.\MoonBrowser_1.1.34_x64-setup.exe /S
```

## Setting MoonBrowser as Your Default Browser

1. Open **Settings** inside MoonBrowser (gear icon in the toolbar).
2. Click **Set as Default** to jump directly to Windows 11 Default Apps for MoonBrowser.
3. Click **Set default** at the top of the Windows Settings page.

## Uninstalling Cleanly

1. Open **Windows Settings → Apps → Installed apps**.
2. Search for **MoonBrowser** and click **Uninstall**.
3. The uninstaller cleans up registry entries and asks whether to keep or remove your local profile data.
