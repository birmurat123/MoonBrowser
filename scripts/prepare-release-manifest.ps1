<#
.SYNOPSIS
  Build a signed Windows updater artifact (.sig) and generate a unified GitHub Releases `latest.json`
  manifest for both Windows (tauri-plugin-updater) and Android (in-app new-version checker).
  Prepares files locally in dist-final\ — does NOT publish anything automatically.
#>
param(
  [Parameter(Mandatory = $true)]
  [string]$GitHubRepo, # e.g. "birmurat123/MoonBrowser"

  [string]$Notes = "MoonBrowser update",
  [string]$PrivateKeyPath = (Join-Path $env:USERPROFILE ".moonbrowser-signing\moonbrowser-updater.key"),
  [string]$PrivateKeyPassword = ""
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$tauriConf = Get-Content (Join-Path $root "windows\src-tauri\tauri.conf.json") -Raw | ConvertFrom-Json
$ver = $tauriConf.version
$tag = "v$ver"

if (-not (Test-Path $PrivateKeyPath)) {
  throw "Signing private key not found at $PrivateKeyPath. Generate one with: npx tauri signer generate -w `"$PrivateKeyPath`""
}

Write-Host "Building signed MoonBrowser $tag for GitHub repo $GitHubRepo..."
$env:TAURI_SIGNING_PRIVATE_KEY = (Get-Content $PrivateKeyPath -Raw).Trim()
if ($PrivateKeyPassword) {
  $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = $PrivateKeyPassword
}

cmd /c "call `"$root\windows\build-env.cmd`" && cd /d `"$root\windows`" && npx tauri build --config src-tauri/tauri.updater-sign.conf.json"
if ($LASTEXITCODE -ne 0) {
  throw "Signed Windows build failed with exit code $LASTEXITCODE"
}

$bundleDir = Join-Path $root "windows\src-tauri\target\release\bundle\nsis"
$exeName = "MoonBrowser_${ver}_x64-setup.exe"
$exePath = Join-Path $bundleDir $exeName
$sigPath = "$exePath.sig"
if (-not (Test-Path $sigPath)) {
  throw "Expected updater signature not found at $sigPath"
}
$sigContent = (Get-Content $sigPath -Raw).Trim()

$apkPath = Join-Path $root "android\app\build\outputs\apk\release\app-release.apk"
$apkSha256 = if (Test-Path $apkPath) { (Get-FileHash $apkPath -Algorithm SHA256).Hash.ToLower() } else { "" }

$pubDate = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
$baseUrl = "https://github.com/$GitHubRepo/releases/download/$tag"

$manifest = [ordered]@{
  version   = $ver
  notes     = $Notes
  pub_date  = $pubDate
  platforms = [ordered]@{
    "windows-x86_64" = [ordered]@{
      signature = $sigContent
      url       = "$baseUrl/$exeName"
    }
  }
  android   = [ordered]@{
    version = $ver
    url     = "$baseUrl/MoonBrowser-android.apk"
    sha256  = $apkSha256
  }
}

$outDir = Join-Path $root "dist-final"
New-Item -ItemType Directory -Path $outDir -Force | Out-Null
$manifestPath = Join-Path $outDir "latest.json"
$manifest | ConvertTo-Json -Depth 5 | Set-Content -Path $manifestPath -Encoding UTF8

Write-Host ""
Write-Host "Prepared signed release manifest at: $manifestPath"
Write-Host "Upload to GitHub Release $tag (manual publish):"
Write-Host "  1. $exePath"
Write-Host "  2. $apkPath"
Write-Host "  3. $manifestPath"
