//! Chat DTOs shared with the frontend (SPEC §5.3, §7).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::options::{GenerationOptions, OptionsPatch, ResolvedOptions};

/// Role of a stored message. `Event` rows render as dividers (e.g. a model switch).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum MessageRole {
    /// System prompt (not stored by default).
    System,
    /// User message.
    User,
    /// Model answer.
    Assistant,
    /// UI-only event, never sent to the model.
    Event,
}

impl MessageRole {
    /// Database representation.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::User => "user",
            Self::Assistant => "assistant",
            Self::Event => "event",
        }
    }

    /// Parses the database representation.
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "system" => Self::System,
            "user" => Self::User,
            "assistant" => Self::Assistant,
            "event" => Self::Event,
            _ => return None,
        })
    }
}

/// How a message ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum MessageStatus {
    /// Finished normally.
    Complete,
    /// Stopped by the user.
    Stopped,
    /// Failed.
    Error,
}

impl MessageStatus {
    /// Database representation.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Complete => "complete",
            Self::Stopped => "stopped",
            Self::Error => "error",
        }
    }

    /// Parses the database representation.
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "complete" => Self::Complete,
            "stopped" => Self::Stopped,
            "error" => Self::Error,
            _ => return None,
        })
    }
}

/// A conversation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct Chat {
    /// UUID v7.
    pub id: String,
    /// Title (first user message truncated to 50 characters).
    pub title: String,
    /// Model used by this chat: an installed model id, or the model name on `provider_id`.
    pub model_id: Option<String>,
    /// External provider serving `model_id`; `None` means Nido's own runtime.
    pub provider_id: Option<String>,
    /// Per-chat generation overrides.
    pub options_override: Option<OptionsPatch>,
    /// Creation time (unix ms).
    #[ts(type = "number")]
    pub created_at: i64,
    /// Last activity (unix ms).
    #[ts(type = "number")]
    pub updated_at: i64,
    /// Local folder whose files are extra context for this chat (absolute path).
    #[serde(default)]
    pub context_folder: Option<String>,
}

/// A chat as listed in the sidebar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ChatSummary {
    /// UUID v7.
    pub id: String,
    /// Title.
    pub title: String,
    /// Installed model used by this chat.
    pub model_id: Option<String>,
    /// Creation time (unix ms).
    #[ts(type = "number")]
    pub created_at: i64,
    /// Last activity (unix ms).
    #[ts(type = "number")]
    pub updated_at: i64,
}

/// One message of a chat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct Message {
    /// UUID v7.
    pub id: String,
    /// Owning chat.
    pub chat_id: String,
    /// Role.
    pub role: MessageRole,
    /// Text. For `event` messages: the display name of the model switched to.
    pub content: String,
    /// Local image attachments, encoded as data URLs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub images: Option<Vec<String>>,
    /// Local document attachments for user messages, or selected excerpts for assistant replies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub documents: Option<Vec<super::ChatDocument>>,
    /// Reasoning ("thinking") text.
    pub reasoning: Option<String>,
    /// Model that produced the message (or switched to, for events).
    pub model_id: Option<String>,
    /// Resolved generation options used for this answer.
    pub options_snapshot: Option<GenerationOptions>,
    /// Generation speed.
    pub tokens_per_second: Option<f32>,
    /// Legacy generation count, which may be estimated from stream deltas.
    pub token_count: Option<u32>,
    /// Full prompt token count reported by the server.
    pub prompt_token_count: Option<u32>,
    /// Generated token count reported by the server.
    pub generated_token_count: Option<u32>,
    /// How the message ended.
    pub status: MessageStatus,
    /// Creation time (unix ms).
    #[ts(type = "number")]
    pub created_at: i64,
    /// Time spent reasoning before the answer started (ms); `None` without reasoning.
    pub reasoning_ms: Option<u32>,
}

/// A search result: a chat whose title or one of whose messages matched.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ChatSearchHit {
    /// Chat holding the match.
    pub chat_id: String,
    /// Chat title.
    pub title: String,
    /// Matching message; `None` when the title matched.
    pub message_id: Option<String>,
    /// Excerpt around the match.
    pub snippet: String,
    /// Chat last activity (unix ms).
    #[ts(type = "number")]
    pub updated_at: i64,
}

/// A chat with its messages and effective options.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ChatWithMessages {
    /// The chat.
    pub chat: Chat,
    /// Messages in chronological order.
    pub messages: Vec<Message>,
    /// Options resolved through the full chain (SPEC §4.7).
    pub options: ResolvedOptions,
}

/// Events streamed to the UI while an answer is generated (SPEC §4.6).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(
    export,
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum GenerationEvent {
    /// The assistant message exists; deltas follow.
    Started {
        /// Id of the assistant message being written.
        message_id: String,
    },
    /// Reasoning text.
    ReasoningDelta {
        /// Text to append.
        text: String,
    },
    /// Answer text.
    ContentDelta {
        /// Text to append.
        text: String,
    },
    /// Server-reported output tokens so far, including reasoning.
    TokenProgress {
        /// Cumulative number of generated tokens.
        generated_token_count: u32,
    },
    /// Generation ended (the message is persisted).
    Finished {
        /// Generation speed.
        tokens_per_second: Option<f32>,
        /// Legacy generation count, which may be estimated from stream deltas.
        token_count: Option<u32>,
        /// Full prompt token count reported by the server.
        prompt_token_count: Option<u32>,
        /// Generated token count reported by the server.
        generated_token_count: Option<u32>,
        /// True when the user stopped it.
        stopped: bool,
    },
    /// Generation failed (the partial message is persisted with status `error`).
    Error {
        /// What happened.
        error: crate::error::AppError,
    },
}
