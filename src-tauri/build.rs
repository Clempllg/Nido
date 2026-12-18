use std::path::PathBuf;

/// `bundle.externalBin` requires the sidecar to exist at build time. Debug builds (and the
/// workspace checks) must not need a llama.cpp build, so a missing sidecar is replaced by an
/// empty placeholder; the runtime reports a clear error if it is launched. Release builds fail
/// instead: run `scripts/build-llama-server.sh` first.
fn main() {
    let target = std::env::var("TARGET").unwrap_or_default();
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let sidecar = manifest
        .join("binaries")
        .join(format!("llama-server-{target}"));
    println!("cargo:rerun-if-changed={}", sidecar.display());
    if !sidecar.exists() && std::env::var("PROFILE").as_deref() != Ok("release") {
        if let Some(dir) = sidecar.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&sidecar, b"");
    }
    tauri_build::build()
}
