//! Shared application state: core services behind `Arc`.

use std::sync::Arc;

use nido_core::catalog::CatalogService;
use nido_core::chats::ChatService;
use nido_core::download::DownloadManager;
use nido_core::hardware::HardwareService;
use nido_core::models::ModelsService;
use nido_core::provider::ProviderService;
use nido_core::secrets::SecretStore;
use nido_core::settings::SettingsService;

/// Services managed by Tauri and injected into commands.
pub struct AppState {
    /// Hugging Face catalog (search, details, estimates, recommendations).
    pub catalog: CatalogService,
    /// Cancellation sender for the currently running catalog search.
    pub catalog_search: std::sync::Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
    /// Hardware detection (cached).
    pub hardware: Arc<HardwareService>,
    /// Settings persistence.
    pub settings: Arc<SettingsService>,
    /// Resumable downloads.
    pub downloads: DownloadManager,
    /// Installed models.
    pub models: ModelsService,
    /// Chats, options and the inference runtime.
    pub chats: ChatService,
    /// External model providers (Ollama, OpenAI-compatible servers).
    pub providers: ProviderService,
    /// Serializes token changes across the Keychain and catalog client.
    pub hf_token_update: tokio::sync::Mutex<()>,
    /// Where the Hugging Face token lives (macOS Keychain).
    pub secrets: Arc<dyn SecretStore>,
    /// Folder holding `nido.log` (`~/Library/Logs/<identifier>`).
    pub log_dir: std::path::PathBuf,
}
