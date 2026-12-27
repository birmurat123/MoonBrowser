# Build Provenance & Release Verification

**Current release: v1.1.35** (address bar suggestions, Reader Mode and vault upgrades, Ghost Window cleanup, Dec 28, 2026), built from the public GPL-3.0 source in this repository. It includes all v1.1.34 fixes and earlier features and is verified with the same SHA-256 + Ed25519 signed SHA256SUMS.txt procedure described below.

MoonBrowser is free and open-source software by **birmurat**, released under the GNU General Public License v3.0; the source code and all official installers are published publicly on GitHub (`https://github.com/birmurat123/MoonBrowser/releases`). Every release ships with cryptographic verification artifacts so users can verify integrity and authenticity end-to-end before installing or updating.

---

## 1. Release Signing Public Key (Ed25519)

Every release includes:

- `SHA256SUMS.txt` — SHA-256 checksums of all Windows, Linux, and Android release artifacts.
- `SHA256SUMS.txt.sig` — Detached Ed25519 signature over the exact bytes of `SHA256SUMS.txt`, produced offline with a dedicated release-signing private key that is never committed to any repository.

The corresponding Ed25519 public key is embedded directly inside MoonBrowser's Windows, Linux, and Android updaters:

| Field | Value |
|---|---|
| **Algorithm** | Ed25519 (RFC 8032) |
| **Raw Public Key (Base64, 32 bytes)** | `O2Nfs5FxSx/WIJaNH2PHQoTGBYmR9HZFxkzuKUXdeqk=` |
| **Raw Public Key (Hex, 32 bytes)** | `3b635fb391714b1fd620968d1f63c74284c6058991f47645c64cee2945dd7aa9` |
| **Public Key SHA-256 Fingerprint** | `bbb4af0b2ca8d3403f78407a9b20294c5fd64bf9c020f29fa0cc5ff984976e99` |

**Fail-closed updater guarantee:** Before trusting any hash inside `SHA256SUMS.txt`, MoonBrowser's built-in updater downloads `SHA256SUMS.txt.sig` from the same GitHub Release and verifies the Ed25519 signature against the embedded public key. If the signature is missing, malformed, or invalid—or if the downloaded installer's SHA-256 does not match `SHA256SUMS.txt`—the downloaded file is deleted immediately and nothing is executed.

---

## 2. How to Verify a Release Manually

Download the installer, `SHA256SUMS.txt`, and `SHA256SUMS.txt.sig` from the GitHub Release page into the same directory.

### Step A — Verify the Ed25519 Signature on `SHA256SUMS.txt`

Using Node.js 18+ (Windows, Linux, or macOS):

```bash
node -e '
const fs = require("fs");
const crypto = require("crypto");
const rawPub = Buffer.from("3b635fb391714b1fd620968d1f63c74284c6058991f47645c64cee2945dd7aa9", "hex");
const spkiPrefix = Buffer.from("302a300506032b6570032100", "hex");
const pubKey = crypto.createPublicKey({ key: Buffer.concat([spkiPrefix, rawPub]), format: "der", type: "spki" });
const manifest = fs.readFileSync("SHA256SUMS.txt");
const sig = Buffer.from(fs.readFileSync("SHA256SUMS.txt.sig", "utf8").trim(), "base64");
const ok = crypto.verify(null, manifest, pubKey, sig);
console.log("Ed25519 signature valid:", ok);
if (!ok) process.exit(1);
'
```

### Step B — Verify the Installer's SHA-256 Checksum

**Linux / macOS:**

```bash
sha256sum -c --ignore-missing SHA256SUMS.txt
```

**Windows (PowerShell):**

```powershell
Get-FileHash .\MoonBrowser_1.1.35_x64-setup.exe -Algorithm SHA256
# Compare the lowercase hash against the matching line in SHA256SUMS.txt
Get-Content .\SHA256SUMS.txt
```

---

## 3. CI Build Provenance Attestations

Linux release binaries (`.deb` and `.AppImage`) are compiled on GitHub-hosted Ubuntu 22.04 runners via `.github/workflows/build-linux.yml` with deterministic path remapping (`--remap-path-prefix`) and signed SLSA build provenance attestations generated via `actions/attest-build-provenance`.

When attestations are published alongside a release, you can verify them with the GitHub CLI:

```bash
gh attestation verify MoonBrowser-1.1.35-x86_64.AppImage --repo birmurat123/MoonBrowser
```
