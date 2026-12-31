fn main() {
    // ggml fragt per @available nach der macOS-Fassung; die Funktion dafür liegt in der Clang-Laufzeit.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        let out = std::process::Command::new("xcrun").args(["clang", "--print-resource-dir"]).output().expect("clang fehlt");
        let dir = String::from_utf8_lossy(&out.stdout);
        println!("cargo:rustc-link-search={}/lib/darwin", dir.trim());
        println!("cargo:rustc-link-lib=static=clang_rt.osx");
    }
    tauri_build::build()
}
