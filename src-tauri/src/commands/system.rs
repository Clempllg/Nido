//! App-level commands (logs).

use nido_core::error::{AppError, ErrorCode};
use tauri::State;

use crate::state::AppState;

/// Shows the folder holding `nido.log` in Finder (SPEC §6.8 About).
#[tauri::command]
pub async fn open_logs_folder(state: State<'_, AppState>) -> Result<(), AppError> {
    let dir = state.log_dir.clone();
    std::fs::create_dir_all(&dir).map_err(|e| {
        AppError::new(ErrorCode::Io, "File operation failed").with_details(e.to_string())
    })?;
    tauri_plugin_opener::reveal_item_in_dir(dir).map_err(|e| {
        AppError::new(ErrorCode::Io, "File operation failed").with_details(e.to_string())
    })
}
