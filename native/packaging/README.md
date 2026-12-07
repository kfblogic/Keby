# Keby Island (native) — Packaging & Updater

## Sparse Package Decision (Feature 16)

**Decision: Keep the sparse package (`keby-sparse.msix` + `resources.pri` + `Assets/*.png`).**

Why:
1. Live notifications (`native/src/notify.rs`) use `Windows.UI.Notifications.Management.UserNotificationListener`, which Windows only grants to apps that have a package identity (`Keby.Island`).
2. When an external-location sparse package is registered, Windows reads taskbar, Task Manager, and Alt+Tab icons from `resources.pri` and `Assets\Square44x44Logo.targetsize-*.png` next to the `.exe`. Without them, the packaged app shows a blank taskbar icon.
3. If the dev certificate is not trusted on a user's machine yet, `nsis-hooks.nsh` still lets the NSIS installer succeed — the app runs normally, just without live notifications.

## Prerequisites

- **Rust + `cargo-packager`**: `cargo install cargo-packager --locked`
- **Windows SDK** (`makeappx.exe`, `makepri.exe`, `signtool.exe`) — used by `build-sparse.ps1`
- **Minisign** (`minisign.exe` in `PATH`) — signs the NSIS setup `.exe` using `~/.tauri/keby.key` (same public key embedded in `native/src/updater.rs`)
- **GitHub CLI** (`gh`) — publishes releases to `kfblogic/keby-island-releases`

## Usage

1. First time per machine, create and trust the self-signed sparse-package certificate:
   ```powershell
   powershell -ExecutionPolicy Bypass -File native\packaging\make-cert.ps1
   # Then in an elevated PowerShell:
   Import-Certificate -FilePath "native\packaging\cert\keby-dev.cer" -CertStoreLocation Cert:\LocalMachine\TrustedPeople
   ```
2. Bump `version` in both `native/Cargo.toml` and `native/packaging/Packager.toml`.
3. Dry-run build + sign locally (no GitHub publish):
   ```powershell
   powershell -ExecutionPolicy Bypass -File native\packaging\release.ps1 -Notes "Release notes" -DryRun
   ```
4. Publish to GitHub Releases:
   ```powershell
   powershell -ExecutionPolicy Bypass -File native\packaging\release.ps1 -Notes "Release notes"
   ```

## Feature 17 (Cutover) Checklist

When `src-tauri/` is removed:
- Move `src-tauri/icons/` to `native/icons/` (or repo root `icons/`).
- Rename binary in `native/Cargo.toml` to `keby-island`, update `Packager.toml` (`name`, `binaries[0].path`, `icons`, `nsis.*`), and update `native/packaging/sparse/AppxManifest.xml` (`Executable="keby-island.exe"`).
