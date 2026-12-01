//! Embeds the icon (resource ID 1) and version info into the executables.

const ICON: &str = "../../assets/icon/pwa-runtime.ico";

fn main() {
    println!("cargo:rerun-if-changed={ICON}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon(ICON)
        .set("ProductName", "PWA Runtime")
        .set("FileDescription", "PWA Runtime")
        .set("CompanyName", "pwa-runtime");
    if let Err(e) = resource.compile() {
        panic!("failed to embed Windows resources: {e}");
    }
}
