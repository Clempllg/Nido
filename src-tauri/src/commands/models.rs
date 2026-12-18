//! Installed-model commands (SPEC §5.3) and storage helpers.

use std::path::PathBuf;

use nido_core::error::{AppError, ErrorCode};
use nido_core::estimate::EstimateEnv;
use nido_core::hardware::MemorySnapshot;
use nido_core::models::{
    default_store_roots, DiskUsage, ImportResult, ImportScan, InstalledEstimate, InstalledModel,
};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

use crate::state::AppState;

fn io_error(e: impl std::fmt::Display) -> AppError {
    AppError::new(ErrorCode::Io, "File operation failed").with_details(e.to_string())
}

/// Installed models with their rating for this Mac.
#[tauri::command]
pub async fn list_installed_models(
    state: State<'_, AppState>,
) -> Result<Vec<InstalledModel>, AppError> {
    let context = state.settings.get().await?.engine.estimate_context_length;
    // Ratings are optional: without a hardware profile the list is still returned.
    let env = match state.hardware.profile().await {
        Ok(p) => Some(EstimateEnv {
            budget_bytes: p.usable_bytes(),
            bandwidth_gbps: p.memory_bandwidth_gbps,
        }),
        Err(_) => None,
    };
    Ok(state.models.list(env, context).await?)
}

/// Looks for GGUF files already on this Mac (Ollama, LM Studio, Hugging Face cache and the
/// optional folder `custom_dir`). Read-only: nothing is copied or changed.
#[tauri::command]
pub async fn scan_importable_models(
    state: State<'_, AppState>,
    custom_dir: Option<String>,
) -> Result<ImportScan, AppError> {
    let context = state.settings.get().await?.engine.estimate_context_length;
    let env = match state.hardware.profile().await {
        Ok(p) => Some(EstimateEnv {
            budget_bytes: p.usable_bytes(),
            bandwidth_gbps: p.memory_bandwidth_gbps,
        }),
        Err(_) => None,
    };
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let mut roots = default_store_roots(&home, &|k| std::env::var(k).ok());
    roots.custom = custom_dir.filter(|d| !d.is_empty()).map(PathBuf::from);
    if roots.custom.as_deref().is_some_and(|d| !d.is_absolute()) {
        return Err(AppError::new(
            ErrorCode::InvalidInput,
            "The folder to scan must be an absolute path",
        ));
    }
    Ok(state.models.scan_importable(roots, env, context).await?)
}

/// Registers models found by the last scan, in place (no copy). Their files stay where they
/// are and are never deleted by Nido.
#[tauri::command]
pub async fn import_models(
    state: State<'_, AppState>,
    keys: Vec<String>,
) -> Result<ImportResult, AppError> {
    Ok(state.models.import(keys).await?)
}

/// Deletes an installed model and its files. Imported models are only unregistered.
#[tauri::command]
pub async fn delete_model(state: State<'_, AppState>, id: String) -> Result<(), AppError> {
    // Delete guard: a loaded model is unloaded first so its files are never removed under a
    // running server (the UI asks for confirmation before calling this).
    if state.chats.runtime().current_model_id().as_deref() == Some(id.as_str()) {
        state.chats.unload_model().await;
    }
    let dir = state.settings.get().await?.models.directory;
    Ok(state.models.delete(&id, &PathBuf::from(dir)).await?)
}

/// Shows a model's file in Finder.
#[tauri::command]
pub async fn reveal_model_in_finder(
    state: State<'_, AppState>,
    id: String,
) -> Result<(), AppError> {
    let path = state.models.first_file_path(&id).await?;
    tauri_plugin_opener::reveal_item_in_dir(path).map_err(io_error)
}

/// Live estimates of the installed models for the model picker. Uses the metadata stored at
/// install time (no network) and the memory budget available right now (SPEC §4.1).
#[tauri::command]
pub async fn estimate_installed_models(
    state: State<'_, AppState>,
    context_length: Option<u32>,
) -> Result<Vec<InstalledEstimate>, AppError> {
    let settings = state.settings.get().await?;
    let context = context_length
        .filter(|c| *c > 0)
        .unwrap_or(settings.engine.estimate_context_length);
    let profile = state.hardware.profile().await?;
    let loaded_bytes = match state.chats.runtime().current_model_id() {
        Some(id) => state.models.get(&id).await.map_or(0, |r| r.total_bytes),
        None => 0,
    };
    let env = EstimateEnv {
        budget_bytes: profile.effective_budget(&MemorySnapshot::current(), loaded_bytes),
        bandwidth_gbps: profile.memory_bandwidth_gbps,
    };
    Ok(state.models.estimate_installed(env, context).await?)
}

/// Disk usage of the models folder.
#[tauri::command]
pub async fn get_disk_usage(state: State<'_, AppState>) -> Result<DiskUsage, AppError> {
    let dir = state.settings.get().await?.models.directory;
    Ok(state.models.disk_usage(&PathBuf::from(dir)).await?)
}

/// Shows the models folder in Finder, creating it if needed.
#[tauri::command]
pub async fn reveal_models_directory(state: State<'_, AppState>) -> Result<(), AppError> {
    let dir = PathBuf::from(state.settings.get().await?.models.directory);
    std::fs::create_dir_all(&dir).map_err(io_error)?;
    tauri_plugin_opener::reveal_item_in_dir(dir).map_err(io_error)
}

/// Opens a native folder picker; returns the chosen path or `None` if cancelled.
#[tauri::command]
pub async fn pick_models_directory(app: AppHandle) -> Result<Option<String>, AppError> {
    let picked =
        tauri::async_runtime::spawn_blocking(move || app.dialog().file().blocking_pick_folder())
            .await
            .map_err(io_error)?;
    Ok(picked
        .and_then(|p| p.into_path().ok())
        .map(|p| p.to_string_lossy().into_owned()))
}

/// Stores or removes (empty/`None`) the Hugging Face token in the macOS Keychain.
#[tauri::command]
pub async fn set_hf_token(
    state: State<'_, AppState>,
    token: Option<String>,
) -> Result<(), AppError> {
    let token = nido_core::secrets::normalize_token(token.as_deref());
    if let Some(candidate) = token.as_deref() {
        state
            .catalog
            .hf()
            .validate_token(candidate)
            .await
            .map_err(|error| AppError::from(nido_core::catalog::CatalogError::from(error)))?;
    }
    let _guard = state.hf_token_update.lock().await;
    let secrets = std::sync::Arc::clone(&state.secrets);
    let stored = token.clone();
    tauri::async_runtime::spawn_blocking(move || match &stored {
        Some(t) => secrets.set(t),
        None => secrets.delete(),
    })
    .await
    .map_err(io_error)??;
    state.catalog.hf().set_token(token);
    Ok(())
}

/// Whether a Hugging Face token is configured (the token itself never leaves the backend).
#[tauri::command]
pub async fn has_hf_token(state: State<'_, AppState>) -> Result<bool, AppError> {
    Ok(state.catalog.hf().token().is_some())
}
