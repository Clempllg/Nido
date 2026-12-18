//! Runtime commands (SPEC §5.3): load/unload models and stream the runtime state.

use nido_core::error::AppError;
use nido_core::options::LoadOptions;
use nido_core::runtime::RuntimeState;
use tauri::ipc::Channel;
use tauri::State;

use crate::state::AppState;

/// Current runtime state.
#[tauri::command]
pub async fn get_runtime_state(state: State<'_, AppState>) -> Result<RuntimeState, AppError> {
    Ok(state.chats.runtime().state())
}

/// Streams runtime state changes (starting with the current state) until the channel closes.
#[tauri::command]
pub async fn subscribe_runtime(
    state: State<'_, AppState>,
    channel: Channel<RuntimeState>,
) -> Result<(), AppError> {
    let mut rx = state.chats.runtime().subscribe();
    tauri::async_runtime::spawn(async move {
        if channel.send(rx.borrow_and_update().clone()).is_err() {
            return;
        }
        while rx.changed().await.is_ok() {
            let next = rx.borrow_and_update().clone();
            if channel.send(next).is_err() {
                break;
            }
        }
    });
    Ok(())
}

/// Loads a model, replacing the current one. Without `load_options`, saved/Engine settings apply.
#[tauri::command]
pub async fn load_model(
    state: State<'_, AppState>,
    model_id: String,
    load_options: Option<LoadOptions>,
) -> Result<(), AppError> {
    state.chats.load_model(&model_id, load_options).await
}

/// Unloads the current model.
#[tauri::command]
pub async fn unload_model(state: State<'_, AppState>) -> Result<(), AppError> {
    state.chats.unload_model().await;
    Ok(())
}
