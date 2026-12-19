use std::path::PathBuf;

/// `bundle.externalBin` requires the sidecar to exist at build time. Debug builds (and the
/// workspace checks) must not need a llama.cpp build, so a missing sidecar is replaced by an
/// empty placeholder; the runtime reports a clear error if it is launched. Release builds fail
/// instead (also when only an empty placeholder is present): run `scripts/build-llama-server.sh` first.
fn main() {
    let target = std::env::var("TARGET").unwrap_or_default();
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let sidecar = manifest.join("binaries").join(format!(
        "llama-server-{target}{}",
        if target.contains("windows") {
            ".exe"
        } else {
            ""
        }
    ));
    println!("cargo:rerun-if-changed={}", sidecar.display());
    let release = std::env::var("PROFILE").as_deref() == Ok("release");
    if release {
        // A placeholder left over from a debug build must never be bundled.
        let usable = sidecar.metadata().map(|m| m.len() > 0).unwrap_or(false);
        let build_script = if target.contains("windows") {
            "scripts/build-llama-server.ps1"
        } else {
            "scripts/build-llama-server.sh"
        };
        assert!(
            usable,
            "release builds need the real llama-server sidecar at {}: run {build_script}",
            sidecar.display()
        );
    } else if !sidecar.exists() {
        if let Some(dir) = sidecar.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&sidecar, b"");
    }
    tauri_build::build()
}
