# Registers the sparse package for a folder holding keby-island.exe, so that build
# has package identity (live notifications). Default: the `tauri dev` debug build.
# Undo: Get-AppxPackage Keby.Island | Remove-AppxPackage
param([string]$Folder = (Join-Path $PSScriptRoot "..\target\debug"))
$ErrorActionPreference = "Stop"
$msix = Join-Path $PSScriptRoot "out\keby-sparse.msix"
if (-not (Test-Path $msix)) { & (Join-Path $PSScriptRoot "build-sparse.ps1") }
# With an external location Windows reads the logos (taskbar, Task Manager) from
# the exe's folder, not the package.
$stage = Join-Path $PSScriptRoot "out\stage"
Copy-Item -Recurse -Force (Join-Path $stage "Assets"), (Join-Path $stage "resources.pri") $Folder
Get-AppxPackage Keby.Island | Remove-AppxPackage
Add-AppxPackage -Path $msix -ExternalLocation (Resolve-Path $Folder).Path
Write-Host "Registered Keby.Island -> $((Resolve-Path $Folder).Path)"
