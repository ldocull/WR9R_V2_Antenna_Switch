fn main() {
    // Version info in the .exe (Explorer, taskbar, Alt-Tab).
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set("ProductName", "WR9R Antenna Switch");
        res.set("FileDescription", "WR9R Antenna Switch");
        if let Err(e) = res.compile() {
            println!("cargo:warning=could not embed Windows resources: {e}");
        }
    }
}
