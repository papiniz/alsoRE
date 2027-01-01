use std::path::PathBuf;

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("set by cargo"));
    let version = std::env::var("CARGO_PKG_VERSION").expect("set by cargo");
    let installer = root.join(format!("../target/release/bundle/nsis/alsoRE_{version}_x64-setup.exe"));
    let payload = if installer.is_file() {
        installer.canonicalize().expect("the installer exists")
    } else {
        let empty = PathBuf::from(std::env::var("OUT_DIR").expect("set by cargo")).join("empty.bin");
        std::fs::write(&empty, []).expect("cannot write to the build folder");
        empty
    };
    println!("cargo:rerun-if-changed={}", installer.display());
    println!("cargo:rustc-env=ALSORE_PAYLOAD={}", payload.display());
    tauri_build::build()
}
