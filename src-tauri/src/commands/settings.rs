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
    let changes_dir = models_dir_in_patch(&patch)?.is_some();
    let previous_dir = if changes_dir {
        Some(state.settings.get().await?.models.directory)
    } else {
        None
    };
    let settings = state.settings.update(patch).await?;
    // Create the folder only once core accepted the patch; if that fails, put the old one back
    // so the stored setting never points at a folder that cannot be used.
    if changes_dir {
        if let Err(e) = std::fs::create_dir_all(&settings.models.directory) {
            if let Some(previous) = previous_dir {
                let revert = serde_json::json!({ "models": { "directory": previous } });
                let _ = state.settings.update(revert).await;
            }
            return Err(
                AppError::new(ErrorCode::Io, "Could not create the models folder")
                    .with_details(e.to_string()),
            );
        }
    }
    // New downloads use the new folder and the new limit; running ones are unaffected.
    state
        .downloads
        .set_models_dir(std::path::PathBuf::from(&settings.models.directory));
    state
        .downloads
        .set_concurrency(usize::from(settings.downloads.concurrent));
    Ok(settings)
}

/// The models folder requested by a settings patch, which must be an absolute path.
fn models_dir_in_patch(patch: &Value) -> Result<Option<&std::path::Path>, AppError> {
    let Some(dir) = patch.pointer("/models/directory").and_then(Value::as_str) else {
        return Ok(None);
    };
    let path = std::path::Path::new(dir);
    if path.is_absolute() {
        Ok(Some(path))
    } else {
        Err(AppError::new(
            ErrorCode::InvalidInput,
            "The models folder must be an absolute path",
        ))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_relative_models_folder_is_rejected_without_touching_the_disk() {
        let patch = json!({"models": {"directory": "relative/dir"}});
        assert!(models_dir_in_patch(&patch).is_err());
        assert!(!std::path::Path::new("relative/dir").exists());
    }

    #[test]
    fn absolute_and_absent_folders_pass() {
        let dir = std::env::temp_dir().join("nido-test-models");
        let absolute = json!({"models": {"directory": dir}});
        let absent = json!({"general": {}});
        assert!(models_dir_in_patch(&absolute).unwrap().is_some());
        assert!(models_dir_in_patch(&absent).unwrap().is_none());
    }
}
