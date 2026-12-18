//! Commands for external model providers (Ollama, OpenAI-compatible servers).

use nido_core::error::AppError;
use nido_core::provider::{
    ConnectionTest, DetectedProvider, NewProvider, ProviderConfig, ProviderKind, ProviderModel,
    ProviderPatch,
};
use tauri::State;

use crate::state::AppState;

/// Configured providers.
#[tauri::command]
pub async fn list_providers(state: State<'_, AppState>) -> Result<Vec<ProviderConfig>, AppError> {
    state.providers.list().await
}

/// Adds a provider; an API key is stored in the Keychain.
#[tauri::command]
pub async fn add_provider(
    state: State<'_, AppState>,
    provider: NewProvider,
) -> Result<ProviderConfig, AppError> {
    state.providers.add(provider).await
}

/// Edits a provider.
#[tauri::command]
pub async fn update_provider(
    state: State<'_, AppState>,
    id: String,
    patch: ProviderPatch,
) -> Result<ProviderConfig, AppError> {
    state.providers.update(&id, patch).await
}

/// Removes a provider and its stored key.
#[tauri::command]
pub async fn remove_provider(state: State<'_, AppState>, id: String) -> Result<(), AppError> {
    state.providers.remove(&id).await
}

/// Checks a configured provider.
#[tauri::command]
pub async fn test_provider(
    state: State<'_, AppState>,
    id: String,
) -> Result<ConnectionTest, AppError> {
    state.providers.test(&id).await
}

/// Checks an address before it is saved.
#[tauri::command]
pub async fn test_provider_draft(
    state: State<'_, AppState>,
    kind: ProviderKind,
    base_url: String,
    api_key: Option<String>,
    existing_id: Option<String>,
) -> Result<ConnectionTest, AppError> {
    state
        .providers
        .test_draft(kind, &base_url, api_key, existing_id)
        .await
}

/// Models served by a provider.
#[tauri::command]
pub async fn list_provider_models(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<ProviderModel>, AppError> {
    state.providers.list_models(&id).await
}

/// Probes the well-known local ports (Ollama, LM Studio).
#[tauri::command]
pub async fn detect_providers(
    state: State<'_, AppState>,
) -> Result<Vec<DetectedProvider>, AppError> {
    state.providers.detect().await
}
