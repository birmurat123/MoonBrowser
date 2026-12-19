# Security Policy

## Supported Platforms & Versions

Security updates are provided for the latest stable release of MoonBrowser across all supported platforms:

| Platform | Package Format | Supported |
|---|---|---|
| **Windows 10 / 11 (x64)** | NSIS installer (`MoonBrowser_*_x64-setup.exe`) | Latest release |
| **Linux (x86_64)** | `.deb` package and `.AppImage` | Latest release |
| **Android 13+ (API 33+)** | Signed `.apk` (`MoonBrowser-*-android.apk`) | Latest release |

Older versions do not receive backported fixes. Keep MoonBrowser on the latest release (the built-in updater checks GitHub Releases and verifies both Ed25519 signatures and SHA-256 checksums before applying updates).

## Reporting a Vulnerability

**Please do not report security vulnerabilities through public GitHub issues, discussions, or pull requests.**

Report vulnerabilities privately using **GitHub Private Vulnerability Reporting**:

- **Report URL:** https://github.com/birmurat123/MoonBrowser/security/advisories/new

When submitting a report, please include:

1. Affected platform(s) (Windows, Linux, or Android) and MoonBrowser version.
2. Clear reproduction steps or a minimal proof-of-concept.
3. Expected vs. observed security impact (e.g., Ghost Window Tor leak, certificate bypass, updater bypass, sandbox escape, vault disclosure).
4. Any suggested mitigation if you have one.

## Response & Disclosure Timelines

- **Acknowledgement:** Within **48 hours** of submission.
- **Initial triage & severity assessment:** Within **5 business days**.
- **Fix & coordinated disclosure:** Critical and high-severity issues are prioritized for the next immediate release. We coordinate disclosure timing with the reporter once a patched release is published.

## Scope

In-scope security areas include:

- Ghost Window Tor isolation, DNS/WebRTC/timezone leak prevention, and fail-closed proxy enforcement.
- TLS / certificate revocation enforcement (SafeGuard) and HTTPS-Only mode.
- Built-in updater integrity (Ed25519 signature verification of `SHA256SUMS.txt`, SHA-256 hash verification, host/redirect allowlisting).
- Password Vault encryption (Argon2id + AES-256-GCM) and local Wi-Fi sync pairing.
- Adblock / popunder guard bypasses that lead to drive-by downloads or malicious protocol execution.

Out of scope:

- Vulnerabilities strictly inside upstream OS WebView runtimes without a MoonBrowser-specific bypass.
- Social engineering or physical access to an already-unlocked device.

## Verifying Official Releases

All official MoonBrowser releases ship with `SHA256SUMS.txt` and a detached Ed25519 signature (`SHA256SUMS.txt.sig`), plus build provenance attestations. See [BUILD-PROVENANCE.md](BUILD-PROVENANCE.md) for the embedded public key, fingerprint, and step-by-step verification commands.
