//! Shared application state: core services behind `Arc`.

use std::sync::Arc;

use nido_core::catalog::CatalogService;
use nido_core::hardware::HardwareService;
use nido_core::settings::SettingsService;

/// Services managed by Tauri and injected into commands.
pub struct AppState {
    /// Hugging Face catalog (search, details, estimates, recommendations).
    pub catalog: CatalogService,
    /// Hardware detection (cached).
    pub hardware: Arc<HardwareService>,
    /// Settings persistence.
    pub settings: Arc<SettingsService>,
}
