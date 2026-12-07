# Builds and signs packaging/out/keby-sparse.msix. Runs before bundling (tauri.conf.json beforeBundleCommand).
$ErrorActionPreference = "Stop"
$root = $PSScriptRoot
$conf = Get-Content (Join-Path $root "..\tauri.conf.json") -Raw | ConvertFrom-Json
# MSIX wants four parts. Bump the last one whenever the package's assets change:
# Windows caches package logos per version and won't re-read them otherwise.
$version = "$($conf.version).2"

$makeappx = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\makeappx.exe" | Sort-Object FullName -Descending | Select-Object -First 1
if (-not $makeappx) { throw "makeappx.exe not found: install the Windows SDK" }
$bin = $makeappx.DirectoryName

$pfx = Join-Path $root "cert\keby-dev.pfx"
if (-not (Test-Path $pfx)) { & (Join-Path $root "make-cert.ps1") }

$stage = Join-Path $root "out\stage"
Remove-Item -Recurse -Force $stage -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force (Join-Path $stage "Assets") | Out-Null
(Get-Content (Join-Path $root "sparse\AppxManifest.xml") -Raw).Replace("__VERSION__", $version) |
  Set-Content (Join-Path $stage "AppxManifest.xml") -Encoding utf8
foreach ($f in "StoreLogo.png", "Square150x150Logo.png", "Square44x44Logo.png") {
  Copy-Item (Join-Path $root "..\icons\$f") (Join-Path $stage "Assets\$f")
}

# Taskbar / Task Manager / Alt+Tab take the icon from the package, looking up
# Square44x44Logo.targetsize-N(_altform-unplated) through resources.pri. Without
# both, a packaged exe shows a blank icon.
Add-Type -AssemblyName System.Drawing
$src = [System.Drawing.Image]::FromFile((Resolve-Path (Join-Path $root "..\icons\icon.png")))
foreach ($n in 16, 24, 32, 48, 256) {
  $bmp = New-Object System.Drawing.Bitmap $n, $n
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
  $g.DrawImage($src, 0, 0, $n, $n)
  $g.Dispose()
  foreach ($suffix in "", "_altform-unplated") {
    $bmp.Save((Join-Path $stage "Assets\Square44x44Logo.targetsize-$n$suffix.png"), [System.Drawing.Imaging.ImageFormat]::Png)
  }
  $bmp.Dispose()
}
$src.Dispose()

$priconfig = Join-Path $root "out\priconfig.xml"
& "$bin\makepri.exe" createconfig /cf $priconfig /dq en-US /pv 10.0.0 /o | Out-Null
if ($LASTEXITCODE) { throw "makepri createconfig failed ($LASTEXITCODE)" }
& "$bin\makepri.exe" new /pr $stage /cf $priconfig /mn (Join-Path $stage "AppxManifest.xml") /of (Join-Path $stage "resources.pri") /o | Out-Null
if ($LASTEXITCODE) { throw "makepri new failed ($LASTEXITCODE)" }

$msix = Join-Path $root "out\keby-sparse.msix"
& "$bin\makeappx.exe" pack /d $stage /p $msix /nv /o | Out-Null
if ($LASTEXITCODE) { throw "makeappx failed ($LASTEXITCODE)" }
& "$bin\signtool.exe" sign /fd SHA256 /f $pfx /p keby-dev $msix | Out-Null
if ($LASTEXITCODE) { throw "signtool failed ($LASTEXITCODE)" }
Write-Host "Sparse package: $msix ($version)"
