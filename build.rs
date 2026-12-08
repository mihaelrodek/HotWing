//! Windows: put the program icon into `hotwing.exe`, so that the task bar, the Start menu,
//! shortcuts and Explorer show it. Other systems take the icon from their own package files.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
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
