# Builds the signed NSIS installer for Keby Island (native) and publishes it to
# GitHub Releases (`kfblogic/Keby`) with a Tauri-compatible `latest.json`.
#
# Bump `version` in both `native/Cargo.toml` and `native/packaging/Packager.toml` first.
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File native\packaging\release.ps1 -Notes "What changed"
#   powershell -ExecutionPolicy Bypass -File native\packaging\release.ps1 -Notes "Test" -DryRun
param(
  [string]$Notes = "",
  [switch]$DryRun
)
$ErrorActionPreference = "Stop"

$repo = "kfblogic/Keby"
$nativeDir = Resolve-Path (Join-Path $PSScriptRoot "..")
$cargoToml = Get-Content (Join-Path $nativeDir "Cargo.toml") -Raw
if ($cargoToml -notmatch '(?m)^version\s*=\s*"([^"]+)"') {
  throw "Could not read version from native/Cargo.toml"
}
$version = $Matches[1]
$tag = "v$version"

$packagerToml = Get-Content (Join-Path $PSScriptRoot "Packager.toml") -Raw
if ($packagerToml -notmatch '(?m)^version\s*=\s*"([^"]+)"' -or $Matches[1] -ne $version) {
  throw "Version mismatch: native/Cargo.toml is $version, but native/packaging/Packager.toml is $($Matches[1]). Keep them in sync."
}

if (-not $DryRun) {
  # Through cmd: PowerShell 5.1 with "Stop" treats a redirected native stderr line ("release not found") as fatal.
  & cmd /c "gh release view $tag -R $repo >nul 2>&1"
  if ($LASTEXITCODE -eq 0) { throw "$tag is already published. Bump the version first." }
}

# Verify required CLIs before doing a release build.
& cmd /c "cargo packager --version >nul 2>&1"
if ($LASTEXITCODE -ne 0) {
  throw "cargo-packager is not installed. Install it with: cargo install cargo-packager --locked"
}
$minisign = Get-Command minisign -ErrorAction SilentlyContinue
if (-not $minisign) {
  throw "minisign is not installed or not in PATH. Install minisign (https://jedisct1.github.io/minisign/) to sign release installers."
}

# Reuse the existing Tauri minisign secret key (~/.tauri/keby.key) so installed copies verify
# against the same public key in `native/src/updater.rs`.
$key = Join-Path $env:USERPROFILE ".tauri\keby.key"
if (-not (Test-Path $key)) {
  $altKey = Join-Path $env:USERPROFILE ".keby\minisign.key"
  if (Test-Path $altKey) { $key = $altKey } else { throw "Signing key not found: $key" }
}

# Use an isolated target dir if none is set so we never collide with a running dev binary.
if (-not $env:CARGO_TARGET_DIR) {
  $env:CARGO_TARGET_DIR = Join-Path $env:LOCALAPPDATA "Temp\keby-native-release-target"
}

Push-Location $nativeDir
try {
  & cargo build --release
  if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed" }

  # cargo-packager reads binaries[0].path from out-dir (`packaging/dist`).
  $distDir = Join-Path $PSScriptRoot "dist"
  New-Item -ItemType Directory -Force $distDir | Out-Null
  Copy-Item -Force (Join-Path $env:CARGO_TARGET_DIR "release\keby-island.exe") (Join-Path $distDir "keby-island.exe")

  & cargo packager --release --config packaging/Packager.toml
  if ($LASTEXITCODE -ne 0) { throw "cargo packager --release failed" }
} finally {
  Pop-Location
}

$distDir = Join-Path $PSScriptRoot "dist"
$setup = Get-ChildItem -Path $distDir -Filter "*${version}*setup.exe" -Recurse | Select-Object -First 1
if (-not $setup) {
  throw "NSIS installer not found under $distDir for version $version"
}

$out = Join-Path $env:TEMP "keby-native-release-$version"
Remove-Item -Recurse -Force $out -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $out | Out-Null
# No spaces: GitHub would rename the asset and the URL below would miss it.
$name = "keby-island_${version}_x64-setup.exe"
$stagedSetup = Join-Path $out $name
Copy-Item -LiteralPath $setup.FullName $stagedSetup -Force

# Sign the staged installer with minisign and base64-encode the .minisig box to match Tauri's
# `latest.json` signature format (accepted by both `tauri-plugin-updater` and `native/src/updater.rs`).
$minisigPath = "$stagedSetup.minisig"
& $minisign.Source -Sm $stagedSetup -s $key -x $minisigPath
if ($LASTEXITCODE -ne 0) { throw "minisign signing failed" }
$sigBytes = [IO.File]::ReadAllBytes($minisigPath)
$signature = [Convert]::ToBase64String($sigBytes)
Remove-Item -Force $minisigPath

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
# No BOM: PowerShell 5.1's Set-Content would add one and older parsers could reject it.
[IO.File]::WriteAllText((Join-Path $out "latest.json"), $manifest, [Text.UTF8Encoding]::new($false))

if ($DryRun) {
  Write-Host "Dry run complete. Artifacts staged in: $out"
  return
}

$notesText = if ($Notes) { $Notes } else { "Keby Island $version" }
& gh release create $tag $stagedSetup (Join-Path $out "latest.json") -R $repo --title "Keby Island $version" --notes $notesText --latest
if ($LASTEXITCODE -ne 0) { throw "Publishing failed. The installer and latest.json are in $out" }
Remove-Item -Recurse -Force $out
Write-Host "Published $tag"
