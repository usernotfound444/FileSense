fn main() {
    println!("cargo:rerun-if-changed=windows/WebView2Loader.dll");
    // GNU builds import the loader dynamically. Place it next to development
    // executables and test binaries. The bundler also installs it as a resource.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
        let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
        let profile = out.ancestors().nth(3).unwrap();
        for dir in [profile.to_path_buf(), profile.join("deps")] {
            std::fs::create_dir_all(&dir).unwrap();
            let target = dir.join("WebView2Loader.dll");
            let source = "windows/WebView2Loader.dll";
            if std::fs::read(&target).ok() != std::fs::read(source).ok() {
                std::fs::copy(source, target).unwrap();
            }
        }
    }
    tauri_build::build()
}
