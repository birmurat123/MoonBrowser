#!/usr/bin/env bash
set -euo pipefail

# Sign a MoonBrowser SHA256SUMS.txt release manifest with an offline Ed25519 private key
# and immediately verify the resulting SHA256SUMS.txt.sig.
#
# Usage:
#   ./scripts/sign-release-manifest.sh <path/to/SHA256SUMS.txt> [path/to/private.key]
#   (or set MOONBROWSER_RELEASE_KEY_PATH in the environment)

MANIFEST="${1:-}"
KEY_PATH="${2:-${MOONBROWSER_RELEASE_KEY_PATH:-}}"
OUT_PATH="${3:-${MANIFEST}.sig}"

if [[ -z "$MANIFEST" || ! -f "$MANIFEST" ]]; then
  echo "Usage: $0 <path/to/SHA256SUMS.txt> [path/to/private.key] [output.sig]" >&2
  exit 1
fi
if [[ -z "$KEY_PATH" || ! -f "$KEY_PATH" ]]; then
  echo "Error: Ed25519 private key path is required (arg 2 or MOONBROWSER_RELEASE_KEY_PATH)." >&2
  exit 1
fi

if command -v node >/dev/null 2>&1; then
  node -e '
const fs = require("fs");
const crypto = require("crypto");
const [manifestPath, keyPath, outPath] = process.argv.slice(1);
const manifest = fs.readFileSync(manifestPath);
if (manifest.length === 0) throw new Error("Manifest is empty");
const privKey = crypto.createPrivateKey(fs.readFileSync(keyPath, "utf8"));
if (privKey.asymmetricKeyType !== "ed25519") {
  throw new Error("Expected an Ed25519 private key, got: " + privKey.asymmetricKeyType);
}
const sig = crypto.sign(null, manifest, privKey);
const sigB64 = sig.toString("base64") + "\n";
fs.writeFileSync(outPath, sigB64, "utf8");
const pubKey = crypto.createPublicKey(privKey);
if (!crypto.verify(null, manifest, pubKey, Buffer.from(sigB64.trim(), "base64"))) {
  throw new Error("Immediate signature verification failed!");
}
const spki = pubKey.export({ type: "spki", format: "der" });
const fp = crypto.createHash("sha256").update(spki.subarray(spki.length - 32)).digest("hex");
console.log("Signed:      " + manifestPath);
console.log("Signature:   " + outPath);
console.log("Key SHA-256: " + fp);
console.log("Verified:    OK");
' "$MANIFEST" "$KEY_PATH" "$OUT_PATH"
elif command -v openssl >/dev/null 2>&1; then
  TMP_SIG="$(mktemp)"
  TMP_PUB="$(mktemp)"
  trap 'rm -f "$TMP_SIG" "$TMP_PUB"' EXIT
  openssl pkeyutl -sign -inkey "$KEY_PATH" -rawin -in "$MANIFEST" -out "$TMP_SIG"
  base64 -w0 "$TMP_SIG" > "$OUT_PATH"
  printf '\n' >> "$OUT_PATH"
  openssl pkey -in "$KEY_PATH" -pubout -out "$TMP_PUB" 2>/dev/null
  openssl pkeyutl -verify -pubin -inkey "$TMP_PUB" -rawin -in "$MANIFEST" -sigfile "$TMP_SIG" >/dev/null
  echo "Signed:    $MANIFEST"
  echo "Signature: $OUT_PATH"
  echo "Verified:  OK"
else
  echo "Error: node or openssl is required to sign the release manifest." >&2
  exit 1
fi
