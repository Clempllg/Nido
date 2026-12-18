//! Chat and generation commands (SPEC §5.3).

use std::sync::Arc;

use nido_core::chats::{
    Chat, ChatDocument, ChatSearchHit, ChatSummary, ChatWithMessages, FolderSummary,
    GenerationEvent, GenerationSink, Message,
};
use nido_core::error::{AppError, ErrorCode};
use nido_core::options::{LoadOptions, ModelDefaults, OptionsPatch, ResolvedOptions};
use tauri::ipc::Channel;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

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
    provider_id: Option<String>,
) -> Result<Chat, AppError> {
    state.chats.create_chat(model_id, provider_id).await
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
    provider_id: Option<String>,
) -> Result<Option<Message>, AppError> {
    state
        .chats
        .set_chat_model(&id, &model_id, provider_id)
        .await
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

/// Attaches a local folder to a chat as extra context, or detaches it with `None`.
#[tauri::command]
pub async fn set_chat_folder(
    state: State<'_, AppState>,
    id: String,
    path: Option<String>,
) -> Result<Option<FolderSummary>, AppError> {
    state.chats.set_chat_folder(&id, path).await
}

/// What Nido reads from the chat's folder; `None` when the chat has no folder.
#[tauri::command]
pub async fn get_chat_folder(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<FolderSummary>, AppError> {
    state.chats.chat_folder_summary(&id).await
}

/// Opens a native folder picker for a chat folder; `None` if cancelled.
#[tauri::command]
pub async fn pick_chat_folder(app: AppHandle) -> Result<Option<String>, AppError> {
    let picked =
        tauri::async_runtime::spawn_blocking(move || app.dialog().file().blocking_pick_folder())
            .await
            .map_err(|e| {
                AppError::new(ErrorCode::Io, "Could not open the folder picker")
                    .with_details(e.to_string())
            })?;
    Ok(picked
        .and_then(|p| p.into_path().ok())
        .map(|p| p.to_string_lossy().into_owned()))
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
    images: Option<Vec<String>>,
    documents: Option<Vec<ChatDocument>>,
    channel: Channel<GenerationEvent>,
) -> Result<String, AppError> {
    let sink: GenerationSink = Arc::new(move |event| {
        let _ = channel.send(event);
    });
    state
        .chats
        .send_message_with_attachments(
            &chat_id,
            &content,
            images.unwrap_or_default(),
            documents.unwrap_or_default(),
            sink,
        )
        .await
}

/// Extracts document text locally for the chat composer.
#[tauri::command]
pub async fn read_chat_document(name: String, data: String) -> Result<ChatDocument, AppError> {
    nido_core::chats::read_document(name, data).await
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

/// Regenerates an assistant answer, optionally with another (already loaded) model.
#[tauri::command]
pub async fn regenerate(
    state: State<'_, AppState>,
    message_id: String,
    model_id: Option<String>,
    provider_id: Option<String>,
    channel: Channel<GenerationEvent>,
) -> Result<String, AppError> {
    let sink: GenerationSink = Arc::new(move |event| {
        let _ = channel.send(event);
    });
    state
        .chats
        .regenerate(&message_id, model_id, provider_id, sink)
        .await
}

/// The chat as a Markdown document.
#[tauri::command]
pub async fn export_chat_markdown(
    state: State<'_, AppState>,
    id: String,
) -> Result<String, AppError> {
    state.chats.export_chat_markdown(&id).await
}

/// Asks where to save the chat as a Markdown file and writes it. Returns the saved path, or
/// `None` when the user cancelled.
#[tauri::command]
pub async fn save_chat_markdown(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    suggested_name: String,
) -> Result<Option<String>, AppError> {
    let markdown = state.chats.export_chat_markdown(&id).await?;
    let picked = tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .file()
            .add_filter("Markdown", &["md"])
            .set_file_name(suggested_name)
            .blocking_save_file()
    })
    .await
    .map_err(io_error)?;
    let Some(path) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(None);
    };
    std::fs::write(&path, markdown).map_err(io_error)?;
    Ok(Some(path.to_string_lossy().into_owned()))
}

/// Searches chat titles and messages.
#[tauri::command]
pub async fn search_chats(
    state: State<'_, AppState>,
    query: String,
) -> Result<Vec<ChatSearchHit>, AppError> {
    state.chats.search_chats(&query).await
}

fn io_error(e: impl std::fmt::Display) -> AppError {
    AppError::new(ErrorCode::Io, "File operation failed").with_details(e.to_string())
}
