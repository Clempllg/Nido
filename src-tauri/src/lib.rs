//! Tauri adapter for Nido. Keep this crate thin: logic belongs in `nido-core`.

/// Version of the linked `nido-core` library.
pub fn core_version() -> &'static str {
    nido_core::version()
}

/// Builds and runs the Tauri application.
pub fn run() {
    let result = tauri::Builder::default().run(tauri::generate_context!());
    if let Err(err) = result {
        eprintln!("error while running Nido: {err}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn core_is_linked() {
        assert!(!super::core_version().is_empty());
    }
}
