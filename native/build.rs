fn main() {
    slint_build::compile("ui/app.slint").unwrap();
    // The exe icon, also the tray icon (resource id 1).
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new().set_icon("../src-tauri/icons/icon.ico").compile().unwrap();
    }
}
