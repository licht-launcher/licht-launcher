use std::path::PathBuf;

/// Path of the launcher's NSIS setup to embed. Release builds set it; without it
/// the installer is built empty and says so, which keeps development and CI builds simple.
const PAYLOAD_ENV: &str = "LICHT_INSTALLER_PAYLOAD";

fn main() {
    println!("cargo:rerun-if-env-changed={PAYLOAD_ENV}");
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("Cargo sets OUT_DIR"));
    let embedded = out_dir.join("payload.bin");
    match std::env::var_os(PAYLOAD_ENV) {
        Some(source) => {
            let source = PathBuf::from(source);
            println!("cargo:rerun-if-changed={}", source.display());
            std::fs::copy(&source, &embedded)
                .unwrap_or_else(|error| panic!("could not embed {}: {error}", source.display()));
        }
        None => std::fs::write(&embedded, []).expect("could not write the empty payload"),
    }
    tauri_build::build();
}
