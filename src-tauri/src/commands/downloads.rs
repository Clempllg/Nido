//! Download commands (SPEC §5.3): thin wrappers over `nido_core::download`.

use nido_core::download::{DownloadEvent, DownloadJob, JobId};
use nido_core::error::AppError;
use nido_core::estimate::Quant;
use tauri::ipc::Channel;
use tauri::State;

use crate::state::AppState;

/// Starts downloading one quantization of a repository.
#[tauri::command]
pub async fn start_download(
    state: State<'_, AppState>,
    repo_id: String,
    quant: Quant,
) -> Result<JobId, AppError> {
    let files = state.catalog.download_files(&repo_id, &quant).await?;
    Ok(state.downloads.start(&repo_id, &quant, files).await?)
}

/// Pauses a download, keeping the bytes already received.
#[tauri::command]
pub async fn pause_download(state: State<'_, AppState>, id: JobId) -> Result<(), AppError> {
    Ok(state.downloads.pause(&id).await?)
}

/// Resumes a paused download or retries a failed one.
#[tauri::command]
pub async fn resume_download(state: State<'_, AppState>, id: JobId) -> Result<(), AppError> {
    Ok(state.downloads.resume(&id).await?)
}

/// Cancels a download and deletes its partial files (also dismisses finished jobs).
#[tauri::command]
pub async fn cancel_download(state: State<'_, AppState>, id: JobId) -> Result<(), AppError> {
    Ok(state.downloads.cancel(&id).await?)
}

/// Snapshot of every download job.
#[tauri::command]
pub async fn list_downloads(state: State<'_, AppState>) -> Result<Vec<DownloadJob>, AppError> {
    Ok(state.downloads.list())
}

/// Streams job changes to the frontend until the channel is closed.
#[tauri::command]
pub async fn subscribe_downloads(
    state: State<'_, AppState>,
    channel: Channel<DownloadEvent>,
) -> Result<(), AppError> {
    let mut events = state.downloads.subscribe();
    tauri::async_runtime::spawn(async move {
        while let Some(event) = events.next().await {
            if channel.send(event).is_err() {
                break;
            }
        }
    });
    Ok(())
}

/// Deletes the partial files of downloads that no longer exist; returns the bytes freed.
#[tauri::command]
pub async fn cleanup_incomplete_downloads(state: State<'_, AppState>) -> Result<u64, AppError> {
    Ok(state.downloads.cleanup_incomplete().await?)
}
