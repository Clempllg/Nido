//! Core library of Nido.
//!
//! This crate must never depend on Tauri; `src-tauri` is a thin adapter on top of it.

pub mod catalog;
pub mod chats;
pub mod download;
pub mod error;
pub mod estimate;
pub mod gguf;
pub mod hardware;
pub mod ids;
pub mod models;
pub mod options;
pub mod provider;
pub mod runtime;
pub mod secrets;
pub mod settings;
pub mod storage;

/// Returns the version of the `nido-core` crate.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_is_not_empty() {
        assert!(!version().is_empty());
    }
}
