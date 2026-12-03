use std::path::PathBuf;

fn main() {
    let manifest_dir =
        PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let vault_path = manifest_dir
        .join("..")
        .join("..")
        .join("assets")
        .join("strings_vault.bin");
    let cert_path = manifest_dir
        .join("..")
        .join("..")
        .join("certs")
        .join("fitlixo-master.json");
    println!("cargo:rerun-if-changed={}", vault_path.display());
    println!("cargo:rerun-if-changed={}", cert_path.display());
}
