//! Provider DTOs shared with the frontend.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// What kind of server a provider is. Cloud APIs are deliberately not supported: providers are
/// servers running on this Mac or on the local network.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export, rename_all = "kebab-case")]
pub enum ProviderKind {
    /// An Ollama server (`/api/tags`, OpenAI-compatible `/v1`).
    Ollama,
    /// Any OpenAI-compatible server: LM Studio, llama.cpp server, vLLM...
    OpenaiCompatible,
}

impl ProviderKind {
    /// Database representation.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ollama => "ollama",
            Self::OpenaiCompatible => "openai-compatible",
        }
    }

    /// Parses the database representation (unknown values count as OpenAI-compatible).
    pub fn parse(s: &str) -> Self {
        match s {
            "ollama" => Self::Ollama,
            _ => Self::OpenaiCompatible,
        }
    }

    /// Default server address.
    pub fn default_base_url(self) -> &'static str {
        match self {
            Self::Ollama => "http://127.0.0.1:11434",
            Self::OpenaiCompatible => "http://127.0.0.1:1234",
        }
    }

    /// Default display name.
    pub fn default_name(self) -> &'static str {
        match self {
            Self::Ollama => "Ollama",
            Self::OpenaiCompatible => "OpenAI-compatible server",
        }
    }
}

/// Result of the last connection check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum ConnectionStatus {
    /// Never checked.
    Unknown,
    /// The server answered.
    Connected,
    /// Nothing answered at the address.
    Unreachable,
    /// The server rejected the API key.
    Unauthorized,
    /// The server answered something unexpected.
    Error,
}

impl ConnectionStatus {
    /// Database representation.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Connected => "connected",
            Self::Unreachable => "unreachable",
            Self::Unauthorized => "unauthorized",
            Self::Error => "error",
        }
    }

    /// Parses the database representation.
    pub fn parse(s: &str) -> Self {
        match s {
            "connected" => Self::Connected,
            "unreachable" => Self::Unreachable,
            "unauthorized" => Self::Unauthorized,
            "error" => Self::Error,
            _ => Self::Unknown,
        }
    }
}

/// A row of `providers`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderRecord {
    /// UUID v7.
    pub id: String,
    /// Kind.
    pub kind: ProviderKind,
    /// Display name.
    pub name: String,
    /// Server root, e.g. `http://127.0.0.1:11434` (no trailing slash, no `/v1`).
    pub base_url: String,
    /// Whether the provider is offered in the model picker.
    pub enabled: bool,
    /// Whether an API key is stored in the Keychain.
    pub has_api_key: bool,
    /// Outcome of the last check.
    pub last_status: ConnectionStatus,
    /// Error text of the last check.
    pub last_error: Option<String>,
    /// Time of the last check (unix ms).
    pub last_checked_at: Option<i64>,
    /// Creation time (unix ms).
    pub created_at: i64,
}

/// A provider as shown in the UI. The API key itself never leaves the Keychain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ProviderConfig {
    /// UUID v7.
    pub id: String,
    /// Kind.
    pub kind: ProviderKind,
    /// Display name.
    pub name: String,
    /// Server root.
    pub base_url: String,
    /// Whether the provider is offered in the model picker.
    pub enabled: bool,
    /// Whether an API key is stored.
    pub has_api_key: bool,
    /// False when the server is not on this Mac: chats are then sent over the network.
    pub is_loopback: bool,
    /// Outcome of the last check.
    pub status: ConnectionStatus,
    /// Error text of the last check.
    pub last_error: Option<String>,
    /// Time of the last check (unix ms).
    #[ts(type = "number | null")]
    pub last_checked_at: Option<i64>,
}

/// A provider to add.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct NewProvider {
    /// Kind.
    pub kind: ProviderKind,
    /// Display name (defaults to the kind's name).
    pub name: Option<String>,
    /// Server address (defaults to the kind's default).
    pub base_url: Option<String>,
    /// Optional API key, stored in the Keychain.
    pub api_key: Option<String>,
    /// Defaults to enabled.
    pub enabled: Option<bool>,
}

/// Changes to a provider; absent fields are kept.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ProviderPatch {
    /// New display name.
    pub name: Option<String>,
    /// New server address.
    pub base_url: Option<String>,
    /// Enable or disable.
    pub enabled: Option<bool>,
    /// Replaces the stored API key when non-empty.
    pub api_key: Option<String>,
    /// Removes the stored API key.
    #[serde(default)]
    pub clear_api_key: bool,
}

/// Outcome of a connection test.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ConnectionTest {
    /// Result.
    pub status: ConnectionStatus,
    /// Server version when it reports one.
    pub version: Option<String>,
    /// Number of models the server lists.
    pub model_count: Option<u32>,
    /// Round-trip time of the check.
    #[ts(type = "number")]
    pub latency_ms: u64,
    /// Technical detail when the check failed.
    pub message: Option<String>,
}

/// A model served by a provider.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ProviderModel {
    /// Name to send in requests.
    pub id: String,
    /// Name to show.
    pub display_name: String,
    /// Size on disk when the server reports it.
    #[ts(type = "number | null")]
    pub size_bytes: Option<u64>,
    /// e.g. `3.2B`.
    pub parameter_size: Option<String>,
    /// e.g. `Q4_K_M`.
    pub quantization: Option<String>,
    /// Model family when reported.
    pub family: Option<String>,
}

/// A server found on a well-known local port.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct DetectedProvider {
    /// Kind to add it as.
    pub kind: ProviderKind,
    /// Suggested name (`Ollama`, `LM Studio`).
    pub name: String,
    /// Address that was probed.
    pub base_url: String,
    /// Result of the probe.
    pub status: ConnectionStatus,
    /// Server version when reported.
    pub version: Option<String>,
    /// Number of models listed.
    pub model_count: Option<u32>,
    /// True when a configured provider already uses this address.
    pub already_added: bool,
}
