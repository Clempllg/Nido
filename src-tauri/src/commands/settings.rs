//! Settings commands (SPEC §5.3).

use nido_core::error::{AppError, ErrorCode};
use nido_core::settings::Settings;
use serde_json::Value;
use tauri::{AppHandle, State};
use tauri_plugin_autostart::ManagerExt;

use crate::state::AppState;

/// Returns the persisted settings.
#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> Result<Settings, AppError> {
    state.settings.get().await
}

/// Applies a partial settings patch and returns the full, validated settings.
#[tauri::command]
pub async fn update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    patch: Value,
) -> Result<Settings, AppError> {
    // Apply the OS side effect first so a failure leaves the stored value untouched.
    if let Some(enabled) = patch
        .pointer("/general/launchAtLogin")
        .and_then(Value::as_bool)
    {
        let manager = app.autolaunch();
        let current = manager.is_enabled().unwrap_or(false);
        if current != enabled {
            let result = if enabled {
                manager.enable()
            } else {
                manager.disable()
            };
            result.map_err(|e| {
                AppError::new(ErrorCode::Io, "Could not change launch at login")
                    .with_details(e.to_string())
            })?;
        }
    }
    state.settings.update(patch).await
}
