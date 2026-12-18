//! Chats: persistence, option resolution and streaming generation (SPEC §4.6, §4.7, §5.3).
//!
//! [`ChatService`] ties storage, the [`Runtime`] and the installed models together. Commands in
//! `src-tauri` only forward to it.

mod types;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tokio::sync::watch;

pub use types::{
    Chat, ChatSummary, ChatWithMessages, GenerationEvent, Message, MessageRole, MessageStatus,
};

use crate::error::{AppError, ErrorCode};
use crate::ids::{now_ms, uuid_v7};
use crate::models::ModelsService;
use crate::options::{LoadOptions, ModelDefaults, OptionsPatch, ResolvedOptions};
use crate::runtime::{
    ChatMessage, ChatRequest, LoadRequest, Runtime, RuntimeError, RuntimeState, StreamItem,
};
use crate::settings::{NewChatModel, SettingsService};
use crate::storage::{
    chats_repo, installed_models_repo, messages_repo, model_defaults_repo, Database, StorageError,
};

/// Maximum length of an automatic chat title.
pub const TITLE_MAX_CHARS: usize = 50;

/// Receives generation events. Called from the generation task.
pub type GenerationSink = Arc<dyn Fn(GenerationEvent) + Send + Sync>;

struct Inner {
    db: Arc<Database>,
    runtime: Runtime,
    models: ModelsService,
    settings: Arc<SettingsService>,
    /// Stop signals of in-flight generations, by chat id.
    active: Mutex<HashMap<String, watch::Sender<bool>>>,
}

/// Chat operations. Cheap to clone.
#[derive(Clone)]
pub struct ChatService {
    inner: Arc<Inner>,
}

fn task_error(e: impl std::fmt::Display) -> AppError {
    AppError::new(ErrorCode::Unknown, "Background task failed").with_details(e.to_string())
}

/// Title of a chat created from its first user message.
pub fn title_from(content: &str) -> String {
    let collapsed = content.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.chars().take(TITLE_MAX_CHARS).collect()
}

impl ChatService {
    /// Creates the service.
    pub fn new(
        db: Arc<Database>,
        runtime: Runtime,
        models: ModelsService,
        settings: Arc<SettingsService>,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                db,
                runtime,
                models,
                settings,
                active: Mutex::new(HashMap::new()),
            }),
        }
    }

    /// The runtime this service drives.
    pub fn runtime(&self) -> &Runtime {
        &self.inner.runtime
    }

    async fn db<T, F>(&self, f: F) -> Result<T, AppError>
    where
        T: Send + 'static,
        F: FnOnce(&Database) -> Result<T, StorageError> + Send + 'static,
    {
        let db = Arc::clone(&self.inner.db);
        tokio::task::spawn_blocking(move || f(&db))
            .await
            .map_err(task_error)?
            .map_err(AppError::from)
    }

    /// Removes chats that never got a message (called at startup).
    pub async fn prune_empty(&self) -> Result<usize, AppError> {
        self.db(chats_repo::prune_empty).await
    }

    /// Chats with at least one message, most recent first.
    pub async fn list_chats(&self) -> Result<Vec<ChatSummary>, AppError> {
        self.db(chats_repo::list).await
    }

    async fn chat(&self, id: &str) -> Result<Chat, AppError> {
        let key = id.to_string();
        self.db(move |db| chats_repo::get(db, &key))
            .await?
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, "Chat not found"))
    }

    /// Creates a chat. Without `model_id`, picks the loaded model, then the settings' choice.
    pub async fn create_chat(&self, model_id: Option<String>) -> Result<Chat, AppError> {
        self.prune_empty().await?;
        let model_id = match model_id {
            Some(id) => {
                self.inner.models.get(&id).await?;
                Some(id)
            }
            None => self.pick_default_model().await?,
        };
        let now = now_ms();
        let chat = Chat {
            id: uuid_v7(),
            title: String::new(),
            model_id,
            options_override: None,
            created_at: now,
            updated_at: now,
        };
        let stored = chat.clone();
        self.db(move |db| chats_repo::insert(db, &stored)).await?;
        Ok(chat)
    }

    async fn pick_default_model(&self) -> Result<Option<String>, AppError> {
        let settings = self.inner.settings.get().await?;
        let installed = self.inner.models.list(None, 0).await?;
        let usable = |id: &str| installed.iter().any(|m| m.id == id && m.available);
        let last_used = || {
            installed
                .iter()
                .filter(|m| m.available)
                .max_by_key(|m| m.last_used_at.unwrap_or(0))
                .map(|m| m.id.clone())
        };
        let default = settings.general.default_model_id.filter(|id| usable(id));
        let loaded = self
            .inner
            .runtime
            .current_model_id()
            .filter(|id| usable(id));
        Ok(match settings.general.new_chat_model {
            NewChatModel::Default => default.or(loaded).or_else(last_used),
            NewChatModel::LastUsed => loaded.or_else(last_used).or(default),
        })
    }

    /// A chat with its messages and resolved options.
    pub async fn get_chat(&self, id: &str) -> Result<ChatWithMessages, AppError> {
        let chat = self.chat(id).await?;
        let chat_id = chat.id.clone();
        let messages = self.db(move |db| messages_repo::list(db, &chat_id)).await?;
        let options = self.resolve_options(&chat).await?;
        Ok(ChatWithMessages {
            chat,
            messages,
            options,
        })
    }

    /// Options for a chat: defaults, global preset, model defaults, chat override (§4.7).
    pub async fn resolve_options(&self, chat: &Chat) -> Result<ResolvedOptions, AppError> {
        let settings = self.inner.settings.get().await?;
        let mut resolved = ResolvedOptions::from_default_preset(settings.general.default_preset);
        if let Some(model_id) = chat.model_id.clone() {
            if let Some(defaults) = self
                .db(move |db| model_defaults_repo::get(db, &model_id))
                .await?
            {
                resolved.apply(&defaults.generation);
            }
        }
        if let Some(over) = &chat.options_override {
            resolved.apply(over);
        }
        Ok(resolved)
    }

    /// Renames a chat.
    pub async fn rename_chat(&self, id: &str, title: &str) -> Result<(), AppError> {
        let title = title.trim().to_string();
        if title.is_empty() || title.chars().count() > 200 {
            return Err(AppError::new(ErrorCode::InvalidInput, "Invalid chat title"));
        }
        let key = id.to_string();
        let found = self
            .db(move |db| chats_repo::set_title(db, &key, &title))
            .await?;
        found
            .then_some(())
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, "Chat not found"))
    }

    /// Deletes a chat and its messages, stopping its generation first.
    pub async fn delete_chat(&self, id: &str) -> Result<(), AppError> {
        self.stop_generation(id);
        let key = id.to_string();
        self.db(move |db| chats_repo::delete(db, &key)).await?;
        Ok(())
    }

    /// Switches the chat's model. Returns the divider message inserted into the history (none
    /// when the chat has no messages yet or the model did not change).
    pub async fn set_chat_model(
        &self,
        chat_id: &str,
        model_id: &str,
    ) -> Result<Option<Message>, AppError> {
        let chat = self.chat(chat_id).await?;
        let record = self.inner.models.get(model_id).await?;
        if chat.model_id.as_deref() == Some(model_id) {
            return Ok(None);
        }
        self.stop_generation(chat_id);
        let id = chat.id.clone();
        let model = model_id.to_string();
        let event = Message {
            id: uuid_v7(),
            chat_id: chat.id.clone(),
            role: MessageRole::Event,
            content: record.display_name,
            reasoning: None,
            model_id: Some(model_id.to_string()),
            options_snapshot: None,
            tokens_per_second: None,
            token_count: None,
            status: MessageStatus::Complete,
            created_at: now_ms(),
        };
        let stored = event.clone();
        self.db(move |db| {
            let has_history = messages_repo::count_role(db, &id, MessageRole::User)? > 0;
            chats_repo::set_model(db, &id, Some(&model), now_ms())?;
            if has_history {
                messages_repo::insert(db, &stored)?;
            }
            Ok(has_history)
        })
        .await
        .map(|has_history| has_history.then_some(event))
    }

    /// Merges `patch` into the chat's override and returns the resulting options.
    pub async fn set_chat_options(
        &self,
        chat_id: &str,
        patch: OptionsPatch,
    ) -> Result<ResolvedOptions, AppError> {
        let chat = self.chat(chat_id).await?;
        let merged = chat
            .options_override
            .clone()
            .unwrap_or_default()
            .merged_with(&patch);
        let id = chat.id.clone();
        let stored = merged.clone();
        self.db(move |db| chats_repo::set_options_override(db, &id, Some(&stored)))
            .await?;
        self.resolve_options(&Chat {
            options_override: Some(merged),
            ..chat
        })
        .await
    }

    /// Drops the chat's override ("Reset to defaults") and returns the resolved options.
    pub async fn reset_chat_options(&self, chat_id: &str) -> Result<ResolvedOptions, AppError> {
        let chat = self.chat(chat_id).await?;
        let id = chat.id.clone();
        self.db(move |db| chats_repo::set_options_override(db, &id, None))
            .await?;
        self.resolve_options(&Chat {
            options_override: None,
            ..chat
        })
        .await
    }

    /// Stored defaults of a model (empty defaults when none were saved).
    pub async fn get_model_defaults(&self, model_id: &str) -> Result<ModelDefaults, AppError> {
        let key = model_id.to_string();
        Ok(self
            .db(move |db| model_defaults_repo::get(db, &key))
            .await?
            .unwrap_or_default())
    }

    /// Saves the defaults of an installed model.
    pub async fn set_model_defaults(
        &self,
        model_id: &str,
        defaults: ModelDefaults,
    ) -> Result<(), AppError> {
        self.inner.models.get(model_id).await?;
        let key = model_id.to_string();
        self.db(move |db| model_defaults_repo::set(db, &key, &defaults))
            .await
    }

    /// Merges generation and/or load options into a model's saved defaults.
    pub async fn patch_model_defaults(
        &self,
        model_id: &str,
        patch: OptionsPatch,
        load: Option<LoadOptions>,
    ) -> Result<ModelDefaults, AppError> {
        let current = self.get_model_defaults(model_id).await?;
        let next = ModelDefaults {
            generation: current.generation.merged_with(&patch),
            load: load.or(current.load),
        };
        self.set_model_defaults(model_id, next.clone()).await?;
        Ok(next)
    }

    /// Loads an installed model. Without `options`, uses the model's saved load options, then
    /// the Settings > Engine values.
    pub async fn load_model(
        &self,
        model_id: &str,
        options: Option<LoadOptions>,
    ) -> Result<(), AppError> {
        let record = self.inner.models.get(model_id).await?;
        if !record.available {
            return Err(AppError::new(
                ErrorCode::ModelLoadFailed,
                "Model files are missing",
            ));
        }
        let path = record
            .files
            .first()
            .map(|f| std::path::PathBuf::from(&f.path))
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, "Model has no files"))?;
        let options = match options {
            Some(o) => o,
            None => match self.get_model_defaults(model_id).await?.load {
                Some(o) => o,
                None => LoadOptions::from_engine(&self.inner.settings.get().await?.engine),
            },
        };
        let key = model_id.to_string();
        self.db(move |db| installed_models_repo::touch_last_used(db, &key, now_ms()))
            .await?;
        self.inner
            .runtime
            .load_model(LoadRequest {
                model_id: record.id,
                model_path: path,
                weights_bytes: record.total_bytes,
                options,
            })
            .await
            .map_err(AppError::from)
    }

    /// Unloads the current model (cancelling generations).
    pub async fn unload_model(&self) {
        self.inner.runtime.unload().await;
    }

    /// Stops the generation of a chat, if any. The partial answer is kept.
    pub fn stop_generation(&self, chat_id: &str) {
        if let Ok(active) = self.inner.active.lock() {
            if let Some(stop) = active.get(chat_id) {
                let _ = stop.send(true);
            }
        }
    }

    /// True while a chat is generating.
    pub fn is_generating(&self, chat_id: &str) -> bool {
        self.inner
            .active
            .lock()
            .map(|a| a.contains_key(chat_id))
            .unwrap_or(false)
    }

    /// Stores the user message and starts streaming the answer in the background. Returns the
    /// id of the assistant message once generation has started.
    pub async fn send_message(
        &self,
        chat_id: &str,
        content: &str,
        sink: GenerationSink,
    ) -> Result<String, AppError> {
        let content = content.trim().to_string();
        if content.is_empty() {
            return Err(AppError::new(ErrorCode::InvalidInput, "Empty message"));
        }
        let chat = self.chat(chat_id).await?;
        let model_id = chat
            .model_id
            .clone()
            .ok_or_else(|| AppError::new(ErrorCode::ModelLoadFailed, "No model selected"))?;
        let ready = matches!(
            self.inner.runtime.state(),
            RuntimeState::Ready { model_id: ref m, .. } if *m == model_id
        );
        if !ready {
            return Err(AppError::new(
                ErrorCode::ModelLoadFailed,
                "The chat's model is not loaded",
            ));
        }
        let (stop_tx, stop_rx) = watch::channel(false);
        {
            let mut active = self
                .inner
                .active
                .lock()
                .map_err(|_| task_error("lock poisoned"))?;
            if active.contains_key(chat_id) {
                return Err(AppError::new(
                    ErrorCode::InvalidInput,
                    "This chat is already generating",
                ));
            }
            active.insert(chat_id.to_string(), stop_tx);
        }
        match self.prepare(&chat, &content, &model_id).await {
            Ok((request, snapshot, assistant_id)) => {
                let mut epoch = self.inner.runtime.epoch();
                epoch.borrow_and_update();
                sink(GenerationEvent::Started {
                    message_id: assistant_id.clone(),
                });
                let job = Generation {
                    service: self.clone(),
                    chat_id: chat.id.clone(),
                    message_id: assistant_id.clone(),
                    model_id,
                    request,
                    snapshot,
                    sink,
                };
                tokio::spawn(job.run(stop_rx, epoch));
                Ok(assistant_id)
            }
            Err(e) => {
                self.finish_active(chat_id);
                Err(e)
            }
        }
    }

    fn finish_active(&self, chat_id: &str) {
        if let Ok(mut active) = self.inner.active.lock() {
            active.remove(chat_id);
        }
    }

    /// Persists the user message, sets the title and builds the request.
    async fn prepare(
        &self,
        chat: &Chat,
        content: &str,
        model_id: &str,
    ) -> Result<(ChatRequest, crate::options::GenerationOptions, String), AppError> {
        let resolved = self.resolve_options(chat).await?;
        let user = Message {
            id: uuid_v7(),
            chat_id: chat.id.clone(),
            role: MessageRole::User,
            content: content.to_string(),
            reasoning: None,
            model_id: None,
            options_snapshot: None,
            tokens_per_second: None,
            token_count: None,
            status: MessageStatus::Complete,
            created_at: now_ms(),
        };
        let chat_id = chat.id.clone();
        let title = title_from(content);
        let stored = user.clone();
        let model = model_id.to_string();
        let history = self
            .db(move |db| {
                let existing = messages_repo::list(db, &chat_id)?;
                messages_repo::insert(db, &stored)?;
                if !existing.iter().any(|m| m.role == MessageRole::User) {
                    chats_repo::set_title(db, &chat_id, &title)?;
                }
                chats_repo::touch(db, &chat_id, now_ms())?;
                installed_models_repo::touch_last_used(db, &model, now_ms())?;
                Ok(existing)
            })
            .await?;
        let mut messages: Vec<ChatMessage> = history
            .iter()
            .filter(|m| match m.role {
                MessageRole::User => true,
                MessageRole::Assistant => !m.content.is_empty(),
                _ => false,
            })
            .map(|m| ChatMessage {
                role: m.role.as_str().to_string(),
                content: m.content.clone(),
            })
            .collect();
        messages.push(ChatMessage {
            role: "user".into(),
            content: content.to_string(),
        });
        let snapshot = resolved.options.clone();
        Ok((
            ChatRequest {
                messages,
                options: resolved.options,
            },
            snapshot,
            uuid_v7(),
        ))
    }
}

/// One in-flight generation.
struct Generation {
    service: ChatService,
    chat_id: String,
    message_id: String,
    model_id: String,
    request: ChatRequest,
    snapshot: crate::options::GenerationOptions,
    sink: GenerationSink,
}

enum Outcome {
    Complete {
        tokens_per_second: Option<f32>,
        token_count: Option<u32>,
    },
    Stopped,
    Failed(AppError),
}

impl Generation {
    async fn run(self, mut stop: watch::Receiver<bool>, mut epoch: watch::Receiver<u64>) {
        let (mut content, mut reasoning) = (String::new(), String::new());
        let outcome = match self.service.inner.runtime.chat_stream(&self.request).await {
            Err(e) => Outcome::Failed(e.into()),
            Ok(mut stream) => loop {
                tokio::select! {
                    biased;
                    _ = stop.changed() => break Outcome::Stopped,
                    _ = epoch.changed() => break self.interrupted(),
                    item = stream.next() => match item {
                        Ok(Some(StreamItem::Content(text))) => {
                            content.push_str(&text);
                            (self.sink)(GenerationEvent::ContentDelta { text });
                        }
                        Ok(Some(StreamItem::Reasoning(text))) => {
                            reasoning.push_str(&text);
                            (self.sink)(GenerationEvent::ReasoningDelta { text });
                        }
                        Ok(Some(StreamItem::Done { tokens_per_second, token_count })) => {
                            break Outcome::Complete { tokens_per_second, token_count };
                        }
                        Ok(None) => break Outcome::Complete { tokens_per_second: None, token_count: None },
                        Err(e) => break self.failure(e),
                    }
                }
            },
        };
        self.finish(outcome, content, reasoning).await;
    }

    /// The server went away mid-stream: crash/OOM errors are surfaced, anything else is a stop.
    fn interrupted(&self) -> Outcome {
        match self.service.inner.runtime.state() {
            RuntimeState::Error { error, .. } => Outcome::Failed(error),
            _ => Outcome::Stopped,
        }
    }

    fn failure(&self, e: RuntimeError) -> Outcome {
        match self.service.inner.runtime.state() {
            RuntimeState::Error { error, .. } => Outcome::Failed(error),
            _ => Outcome::Failed(e.into()),
        }
    }

    async fn finish(self, outcome: Outcome, content: String, reasoning: String) {
        let (status, tps, count) = match &outcome {
            Outcome::Complete {
                tokens_per_second,
                token_count,
            } => (MessageStatus::Complete, *tokens_per_second, *token_count),
            Outcome::Stopped => (MessageStatus::Stopped, None, None),
            Outcome::Failed(_) => (MessageStatus::Error, None, None),
        };
        let message = Message {
            id: self.message_id.clone(),
            chat_id: self.chat_id.clone(),
            role: MessageRole::Assistant,
            content,
            reasoning: (!reasoning.is_empty()).then_some(reasoning),
            model_id: Some(self.model_id.clone()),
            options_snapshot: Some(self.snapshot.clone()),
            tokens_per_second: tps,
            token_count: count,
            status,
            created_at: now_ms(),
        };
        let chat_id = self.chat_id.clone();
        let saved = self
            .service
            .db(move |db| {
                messages_repo::insert(db, &message)?;
                chats_repo::touch(db, &chat_id, now_ms())
            })
            .await;
        self.service.finish_active(&self.chat_id);
        match (outcome, saved) {
            (_, Err(e)) | (Outcome::Failed(e), _) => {
                (self.sink)(GenerationEvent::Error { error: e })
            }
            (Outcome::Stopped, _) => (self.sink)(GenerationEvent::Finished {
                tokens_per_second: None,
                token_count: None,
                stopped: true,
            }),
            (Outcome::Complete { .. }, _) => (self.sink)(GenerationEvent::Finished {
                tokens_per_second: tps,
                token_count: count,
                stopped: false,
            }),
        }
    }
}

#[cfg(test)]
mod tests;
