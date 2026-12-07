fn main() {
    // Custom manifest = Tauri's default + the sparse-package identity (notifications).
    let windows = tauri_build::WindowsAttributes::new().app_manifest(include_str!("windows-app.manifest"));
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows)).expect("tauri build");
    println!("cargo:rerun-if-changed=windows-app.manifest");
}
