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

/// Returns the text of `THIRD_PARTY_NOTICES.md`, bundled as a Tauri resource (SPEC §6.8 About).
///
/// In development the file is read from the repository root instead.
#[tauri::command]
pub async fn read_third_party_notices(app: tauri::AppHandle) -> Result<String, AppError> {
    use tauri::Manager;
    let bundled = app
        .path()
        .resolve(
            "THIRD_PARTY_NOTICES.md",
            tauri::path::BaseDirectory::Resource,
        )
        .ok();
    let dev = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../THIRD_PARTY_NOTICES.md");
    let path = bundled.filter(|p| p.is_file()).unwrap_or(dev);
    std::fs::read_to_string(path).map_err(|e| {
        AppError::new(ErrorCode::Io, "File operation failed").with_details(e.to_string())
    })
}
