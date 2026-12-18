//! Chat and generation commands (SPEC §5.3).

use std::sync::Arc;

use nido_core::chats::{
    Chat, ChatSummary, ChatWithMessages, GenerationEvent, GenerationSink, Message,
};
use nido_core::error::AppError;
use nido_core::options::{LoadOptions, ModelDefaults, OptionsPatch, ResolvedOptions};
use tauri::ipc::Channel;
use tauri::State;

use crate::state::AppState;

/// Chats for the sidebar, most recent first.
#[tauri::command]
pub async fn list_chats(state: State<'_, AppState>) -> Result<Vec<ChatSummary>, AppError> {
    state.chats.list_chats().await
}

/// Creates a chat (with the given model, or the default one).
#[tauri::command]
pub async fn create_chat(
    state: State<'_, AppState>,
    model_id: Option<String>,
) -> Result<Chat, AppError> {
    state.chats.create_chat(model_id).await
}

/// A chat with its messages and resolved options.
#[tauri::command]
pub async fn get_chat(
    state: State<'_, AppState>,
    id: String,
) -> Result<ChatWithMessages, AppError> {
    state.chats.get_chat(&id).await
}

/// Renames a chat.
#[tauri::command]
pub async fn rename_chat(
    state: State<'_, AppState>,
    id: String,
    title: String,
) -> Result<(), AppError> {
    state.chats.rename_chat(&id, &title).await
}

/// Deletes a chat.
#[tauri::command]
pub async fn delete_chat(state: State<'_, AppState>, id: String) -> Result<(), AppError> {
    state.chats.delete_chat(&id).await
}

/// Changes a chat's model; returns the divider message when one was added.
#[tauri::command]
pub async fn set_chat_model(
    state: State<'_, AppState>,
    id: String,
    model_id: String,
) -> Result<Option<Message>, AppError> {
    state.chats.set_chat_model(&id, &model_id).await
}

/// Updates the chat's generation options and returns the resolved result.
#[tauri::command]
pub async fn set_chat_options(
    state: State<'_, AppState>,
    id: String,
    patch: OptionsPatch,
) -> Result<ResolvedOptions, AppError> {
    state.chats.set_chat_options(&id, patch).await
}

/// Removes the chat's overrides.
#[tauri::command]
pub async fn reset_chat_options(
    state: State<'_, AppState>,
    id: String,
) -> Result<ResolvedOptions, AppError> {
    state.chats.reset_chat_options(&id).await
}

/// Saved defaults of a model.
#[tauri::command]
pub async fn get_model_defaults(
    state: State<'_, AppState>,
    id: String,
) -> Result<ModelDefaults, AppError> {
    state.chats.get_model_defaults(&id).await
}

/// Saves the defaults of a model.
#[tauri::command]
pub async fn set_model_defaults(
    state: State<'_, AppState>,
    id: String,
    defaults: ModelDefaults,
) -> Result<(), AppError> {
    state.chats.set_model_defaults(&id, defaults).await
}

/// Sends a user message; the answer streams through `channel`. Returns the assistant message id.
#[tauri::command]
pub async fn send_message(
    state: State<'_, AppState>,
    chat_id: String,
    content: String,
    channel: Channel<GenerationEvent>,
) -> Result<String, AppError> {
    let sink: GenerationSink = Arc::new(move |event| {
        let _ = channel.send(event);
    });
    state.chats.send_message(&chat_id, &content, sink).await
}

/// Stops the generation of a chat, keeping the partial answer.
#[tauri::command]
pub async fn stop_generation(state: State<'_, AppState>, chat_id: String) -> Result<(), AppError> {
    state.chats.stop_generation(&chat_id);
    Ok(())
}

/// Merges generation and/or load options into a model's saved defaults.
#[tauri::command]
pub async fn patch_model_defaults(
    state: State<'_, AppState>,
    id: String,
    patch: OptionsPatch,
    load: Option<LoadOptions>,
) -> Result<(), AppError> {
    state.chats.patch_model_defaults(&id, patch, load).await?;
    Ok(())
}
