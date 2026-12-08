//! Windows: put the program icon into `hotwing.exe`, so that the task bar, the Start menu,
//! shortcuts and Explorer show it. Other systems take the icon from their own package files.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // The version the program reports and compares with the latest release. A release build
    // takes it from the tag (`HOTWING_VERSION=v1.3.0`, set by the release workflow), so the
    // program can never report an older version than the release it came from. Other builds
    // use the version in Cargo.toml.
    println!("cargo:rerun-if-env-changed=HOTWING_VERSION");
    let version = std::env::var("HOTWING_VERSION").ok().map(|v| v.trim().trim_start_matches('v').to_string()).filter(|v| !v.is_empty()).unwrap_or_else(|| std::env::var("CARGO_PKG_VERSION").unwrap_or_default());
    println!("cargo:rustc-env=HOTWING_VERSION={version}");
    println!("cargo:rerun-if-changed=packaging/windows/hotwing.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("packaging/windows/hotwing.ico");
        res.set("ProductName", "HotWing");
        res.set("FileDescription", "HotWing");
        res.set("LegalCopyright", "Kodek, obrt za računalno programiranje i ostale usluge, vl. Mihael Rodek");
        if let Err(e) = res.compile() {
            // a missing resource compiler must not stop the build: the program only loses its file icon
            println!("cargo:warning=the program icon was not embedded: {e}");
        }
    }
}
