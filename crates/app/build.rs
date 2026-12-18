//! Windows only: embed the app icon and version details in the .exe, so
//! Explorer, the taskbar and the installer show them.
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico")
            .set("ProductName", "Spotidwid")
            .set("FileDescription", "Spotidwid")
            .set("CompanyName", "Spotidwid")
            .set("LegalCopyright", "Copyright © 2026 Mohamed Dwidar. MIT License.")
            .set("InternalName", "spotidwid")
            .set("OriginalFilename", "spotidwid.exe")
            .set("Comments", "A fast, beautiful desktop Spotify player");
        if let Err(e) = res.compile() {
            println!("cargo:warning=couldn't embed the Windows icon: {e}");
        }
    }
}
