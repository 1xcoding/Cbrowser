fn main() {
    println!("cargo:rerun-if-changed=assets/cbrowser.ico");
    println!("cargo:rerun-if-changed=build.rs");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/cbrowser.ico");
    res.set("ProductName", "cbrowser");
    res.set("FileDescription", "cbrowser - web browser");
    res.set("OriginalFilename", "cbrowser.exe");
    res.set("FileVersion", env!("CARGO_PKG_VERSION"));
    res.set("ProductVersion", env!("CARGO_PKG_VERSION"));
    res.set("LegalCopyright", "cbrowser");
    if let Err(err) = res.compile() {
        panic!("Не удалось встроить ресурсы Windows (иконку) в cbrowser.exe: {err}");
    }
}
