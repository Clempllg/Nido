//! Hardware commands (SPEC §5.3).

use nido_core::error::AppError;
use nido_core::hardware::{HardwareProfile, MemorySnapshot};
use tauri::State;

use crate::state::AppState;

/// Returns the cached hardware profile, detecting it on first use.
#[tauri::command]
pub async fn get_hardware_profile(state: State<'_, AppState>) -> Result<HardwareProfile, AppError> {
    Ok((*state.hardware.profile().await?).clone())
}

/// Returns the live memory state.
#[tauri::command]
pub async fn get_memory_snapshot() -> Result<MemorySnapshot, AppError> {
    Ok(MemorySnapshot::current())
}

/// Forces a fresh hardware detection.
#[tauri::command]
pub async fn rescan_hardware(state: State<'_, AppState>) -> Result<HardwareProfile, AppError> {
    Ok((*state.hardware.rescan().await?).clone())
}
