use std::fs;
use std::path::Path;

fn main() {
    let version_file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join(".version");

    let version = fs::read_to_string(&version_file)
        .unwrap_or_else(|_| "0.0.0.0".to_string())
        .trim()
        .to_string();

    println!("cargo:rustc-env=SCODE_VERSION={}", version);
    println!("cargo:rerun-if-changed={}", version_file.display());
}
