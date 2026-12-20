<#
.SYNOPSIS
  Sign a MoonBrowser SHA256SUMS.txt release manifest with an offline Ed25519 private key
  and immediately verify the resulting SHA256SUMS.txt.sig against the matching public key.

.EXAMPLE
  .\scripts\sign-release-manifest.ps1 -ManifestPath .\dist-final\SHA256SUMS.txt -KeyPath $env:MOONBROWSER_RELEASE_KEY_PATH
#>
param(
  [Parameter(Mandatory = $true)]
  [string]$ManifestPath,

  [string]$KeyPath = $env:MOONBROWSER_RELEASE_KEY_PATH,
  [string]$OutputPath = ""
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path $ManifestPath)) {
  throw "Manifest file not found: $ManifestPath"
}
if ([string]::IsNullOrWhiteSpace($KeyPath)) {
  throw "Private key path is required. Pass -KeyPath or set MOONBROWSER_RELEASE_KEY_PATH."
}
if (-not (Test-Path $KeyPath)) {
  throw "Private key file not found: $KeyPath"
}
if ([string]::IsNullOrWhiteSpace($OutputPath)) {
  $OutputPath = "$ManifestPath.sig"
}

node -e "
const fs = require('fs');
const crypto = require('crypto');

const manifestPath = process.argv[1];
const keyPath = process.argv[2];
const outPath = process.argv[3];

const manifest = fs.readFileSync(manifestPath);
if (manifest.length === 0) throw new Error('Manifest is empty');

const privPem = fs.readFileSync(keyPath, 'utf8');
const privKey = crypto.createPrivateKey(privPem);
if (privKey.asymmetricKeyType !== 'ed25519') {
  throw new Error('Expected an Ed25519 private key, got: ' + privKey.asymmetricKeyType);
}

const sig = crypto.sign(null, manifest, privKey);
const sigB64 = sig.toString('base64') + '\n';
fs.writeFileSync(outPath, sigB64, 'utf8');

const pubKey = crypto.createPublicKey(privKey);
const ok = crypto.verify(null, manifest, pubKey, Buffer.from(sigB64.trim(), 'base64'));
if (!ok) throw new Error('Immediate signature verification failed!');

const spkiDer = pubKey.export({ type: 'spki', format: 'der' });
const rawPub = spkiDer.subarray(spkiDer.length - 32);
const fp = crypto.createHash('sha256').update(rawPub).digest('hex');

console.log('Signed:      ' + manifestPath);
console.log('Signature:   ' + outPath);
console.log('Key SHA-256: ' + fp);
console.log('Verified:    OK');
" "$ManifestPath" "$KeyPath" "$OutputPath"

if ($LASTEXITCODE -ne 0) {
  throw "Manifest signing failed with exit code $LASTEXITCODE"
}
