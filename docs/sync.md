# PC ↔ Phone Sync (Local Wi-Fi QR)

MoonBrowser syncs your bookmarks, open tabs, and (when unlocked) password vault directly between your Windows PC and Android phone over your home Wi-Fi — with **zero cloud accounts** and **zero relay servers**.

## How Security Works

- **One-Time Ephemeral Key:** Every pairing session generates a fresh 256-bit key embedded in the QR code.
- **End-to-End Encrypted:** Data transfers over your local network using **AES-256-GCM** authenticated encryption.
- **Private LAN Only:** The Android client accepts only private RFC 1918 LAN IPv4 addresses and rejects public IPs.
- **Auto-Shutdown:** The temporary local listener closes automatically right after the sync finishes (or after timeout).
- **Disabled in Ghost Mode:** Sync is strictly disabled inside Ghost Windows.

## Step-by-Step Sync Guide

1. Connect your Windows PC and Android phone to the **same Wi-Fi network**.
2. On **Windows**, open **Settings → Local Wi-Fi Sync** (or press `Ctrl+K` and choose **Local Wi-Fi Sync**).
3. Click **Start Pairing Session** — MoonBrowser displays a one-time QR code and pairing code.
4. *(Optional)* Unlock your Password Vault on both devices if you also want to merge saved logins and 2FA codes.
5. On **Android**, either:
   - Scan the QR code with your phone's Camera (opens MoonBrowser automatically), **or**
   - Open **MoonBrowser → Settings → Local Wi-Fi Sync** and scan/paste the pairing code.
6. Choose which items to merge (**Bookmarks**, **Open Tabs**, and/or **Password Vault**) and tap **Sync Now**.
7. Both devices merge changes safely without duplicating entries, and the local pairing session shuts down immediately.
