//! Embeds the app icon in the Windows executable, so Explorer, the taskbar
//! and the installer's Start menu shortcut show it, and has Windows take
//! the DLLs the program is linked with from its own folder.

fn main() {
    println!("cargo:rerun-if-changed=assets/app_icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/app_icon.ico");
        if let Err(e) = res.compile() {
            println!("cargo:warning=the app icon was not embedded: {e}");
        }
        // LOAD_LIBRARY_SEARCH_SYSTEM32: not from the folder the program lies
        // in, where a stranger's file of a DLL's name would run (a Downloads
        // folder). For DLLs loaded later main.rs asks the same.
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
        }
    }
}
