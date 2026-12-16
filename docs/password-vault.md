# Password Vault, 2FA & Passkeys

MoonBrowser includes a built-in **local encrypted password vault** — no cloud account, no subscription, and no third-party server ever sees your credentials.

## Encryption & Unlock

- **Encryption:** AES-256-GCM authenticated encryption with Argon2id key derivation.
- **Storage:** Stored locally on your device only.
- **Biometric Unlock:** Unlock with **Windows Hello** on Windows 11 or **BiometricPrompt** (fingerprint/face) on Android, plus master passphrase fallback.
- **Clipboard Hygiene:** Passwords copied from the vault are marked sensitive and automatically cleared from the clipboard after 30 seconds.

## Setting Up Your Vault

1. Click the **Lock** icon in the toolbar (or open **Vault** from the menu on Android).
2. Create a strong master passphrase.
3. *(Optional)* Enable Windows Hello / Android biometric unlock for quick access.

## Key Vault Features

- **Auto-Fill & Origin Verification:** MoonBrowser verifies the native page origin before autofilling saved credentials so iframes or spoofed domains cannot steal logins.
- **Password & Passphrase Generator:** Generate high-entropy random passwords or memorable multi-word passphrases with a live entropy strength bar.
- **Built-in 2FA (TOTP) Codes:** Add an `otpauth://` URI or Base32 secret to any vault entry to display live 6-digit RFC 6238 TOTP codes with a countdown timer and 1-click copy.
- **On-Demand Breach Alerts:** Click **Check Breaches** to verify your saved passwords using k-anonymity (only the first 5 characters of a SHA-1 hash are sent — your password never leaves your device). Breached, weak, and reused passwords are flagged with badges.
- **Passkeys:** Supports native Windows Hello WebAuthn passkeys and conditional autofill on Windows 11.
- **CSV Import & Encrypted Export:** Import passwords (including optional TOTP columns) directly from a local CSV file, or export/import an encrypted `.moonvault` backup.
- **PC ↔ Phone Vault Sync:** When your vault is unlocked on both devices, you can sync vault entries (including 2FA secrets) directly over your local Wi-Fi using [Local Wi-Fi Sync](sync.md).
