use std::fs;
use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let root = manifest_dir.parent().expect("installer should live inside the cbrowser repo");
    let payload = root.join("target").join("release").join("cbrowser.exe");
    let app_manifest = root.join("Cargo.toml");
    let icon = root.join("assets").join("cbrowser.ico");

    println!("cargo:rerun-if-changed={}", payload.display());
    println!("cargo:rerun-if-changed={}", app_manifest.display());
    println!("cargo:rerun-if-changed={}", icon.display());
    println!("cargo:rerun-if-changed=build.rs");

    if !payload.is_file() {
        panic!(
            "Не найден собранный браузер: {}\nСначала выполните: cargo build --release",
            payload.display()
        );
    }

    let version = fs::read_to_string(&app_manifest)
        .ok()
        .and_then(|text| {
            let mut in_package = false;
            for line in text.lines() {
                let line = line.trim();
                if line.starts_with('[') {
                    in_package = line == "[package]";
                    continue;
                }
                if in_package && line.starts_with("version") {
                    if let Some(start) = line.find('"') {
                        if let Some(end) = line[start + 1..].find('"') {
                            return Some(line[start + 1..start + 1 + end].to_string());
                        }
                    }
                }
            }
            None
        })
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string());

    println!("cargo:rustc-env=CBROWSER_VERSION={version}");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon(&icon.display().to_string());
        res.set("ProductName", "cbrowser");
        res.set("FileDescription", "cbrowser setup and updater");
        res.set("OriginalFilename", "cbrowser-setup.exe");
        res.set("FileVersion", &version);
        res.set("ProductVersion", &version);
        res.set("LegalCopyright", "cbrowser");
        if let Err(err) = res.compile() {
            panic!("Не удалось встроить ресурсы Windows (иконку) в установщик: {err}");
        }
    }
}
