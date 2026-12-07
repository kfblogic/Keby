# Builds the signed installer and publishes it as the update for installed copies.
# Version comes from package.json: bump it first (package.json, package-lock.json,
# src-tauri/tauri.conf.json, src-tauri/Cargo.toml).
#
#   powershell -ExecutionPolicy Bypass -File src-tauri\packaging\release.ps1 -Notes "What changed"
param([string]$Notes = "")
$ErrorActionPreference = "Stop"

$repo = "kfblogic/keby-island-releases"
$root = Resolve-Path (Join-Path $PSScriptRoot "..\..")
Set-Location $root

$version = (Get-Content package.json -Raw | ConvertFrom-Json).version
$tag = "v$version"
# Through cmd: PowerShell 5.1 with "Stop" treats a redirected native stderr line ("release not found") as fatal.
& cmd /c "gh release view $tag -R $repo >nul 2>&1"
if ($LASTEXITCODE -eq 0) { throw "$tag is already published. Bump the version first." }

$key = Join-Path $env:USERPROFILE ".tauri\keby.key"
if (-not (Test-Path $key)) { throw "Signing key not found: $key" }
$secure = Read-Host "Signing key password" -AsSecureString
$env:TAURI_SIGNING_PRIVATE_KEY = (Get-Content $key -Raw).Trim()
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = [Net.NetworkCredential]::new("", $secure).Password

& npm run tauri build
if ($LASTEXITCODE -ne 0) { throw "Build failed" }
Remove-Item Env:TAURI_SIGNING_PRIVATE_KEY, Env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD

$setup = "src-tauri\target\release\bundle\nsis\Keby Island_${version}_x64-setup.exe"
$signature = (Get-Content "$setup.sig" -Raw).Trim()

$out = Join-Path $env:TEMP "keby-release-$version"
New-Item -ItemType Directory -Force $out | Out-Null
# No spaces: GitHub would rename the asset and the URL below would miss it.
$name = "keby-island_${version}_x64-setup.exe"
Copy-Item -LiteralPath $setup (Join-Path $out $name) -Force

$manifest = @{
  version   = $version
  notes     = $Notes
  pub_date  = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
  platforms = @{
    "windows-x86_64" = @{
      signature = $signature
      url       = "https://github.com/$repo/releases/download/$tag/$name"
    }
  }
} | ConvertTo-Json -Depth 4
# No BOM: PowerShell 5.1's Set-Content would add one and the updater couldn't parse it.
[IO.File]::WriteAllText((Join-Path $out "latest.json"), $manifest, [Text.UTF8Encoding]::new($false))

$notesText = if ($Notes) { $Notes } else { "Keby Island $version" }
& gh release create $tag (Join-Path $out $name) (Join-Path $out "latest.json") -R $repo --title "Keby Island $version" --notes $notesText --latest
if ($LASTEXITCODE -ne 0) { throw "Publishing failed. The installer is in $out" }
Remove-Item -Recurse -Force $out
Write-Host "Published $tag"
