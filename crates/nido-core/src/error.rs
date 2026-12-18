//! Application error type shared with the frontend (SPEC §9).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::hardware::HardwareError;
use crate::storage::StorageError;

/// Machine-readable error category; the frontend maps it to a user-facing message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum ErrorCode {
    /// File has no readable document text.
    DocumentUnreadable,
    /// Attachment exceeds the extraction or size limit.
    DocumentTooLarge,
    /// An external provider was selected for a document conversation.
    DocumentsLocalOnly,
    /// The folder attached to a chat is missing or cannot be read.
    FolderUnavailable,
    /// Hardware could not be detected.
    HardwareDetectionFailed,
    /// No network connection.
    NetworkUnavailable,
    /// Hugging Face rate limit reached.
    HfRateLimited,
    /// Hugging Face rejected the credentials.
    HfUnauthorized,
    /// The repository is unavailable or private.
    HfUnavailable,
    /// The repository is disabled.
    HfDisabled,
    /// The repository egress limit has been reached.
    HfEgressLimit,
    /// The repository is gated.
    HfGated,
    /// The requested item does not exist.
    NotFound,
    /// The file is not a valid GGUF.
    InvalidGguf,
    /// Not enough free disk space.
    InsufficientDiskSpace,
    /// A downloaded file failed SHA-256 verification.
    ChecksumMismatch,
    /// A download failed.
    DownloadFailed,
    /// A model could not be loaded.
    ModelLoadFailed,
    /// Not enough memory.
    OutOfMemory,
    /// The inference server crashed.
    RuntimeCrashed,
    /// Generation failed.
    GenerationFailed,
    /// Database failure.
    Database,
    /// File system failure.
    Io,
    /// The operation was cancelled.
    Cancelled,
    /// A request contained an invalid value (addition to the SPEC §9 list, used by settings).
    InvalidInput,
    /// A model provider (Ollama, an OpenAI-compatible server) cannot be reached.
    ProviderUnreachable,
    /// A model provider rejected the credentials.
    ProviderUnauthorized,
    /// Image attachments require a compatible local vision model.
    VisionUnavailable,
    /// Unclassified failure (addition to the SPEC §9 list).
    Unknown,
}

/// Error returned by every Tauri command.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, thiserror::Error)]
#[error("{code:?}: {message}")]
#[ts(export)]
pub struct AppError {
    /// Error category.
    pub code: ErrorCode,
    /// Short English description, intended for logs; the UI shows its own message.
    pub message: String,
    /// Optional technical details.
    pub details: Option<String>,
}

impl AppError {
    /// Creates an error without details.
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            details: None,
        }
    }

    /// Attaches technical details.
    pub fn with_details(mut self, details: impl Into<String>) -> Self {
        self.details = Some(details.into());
        self
    }
}

impl From<HardwareError> for AppError {
    fn from(err: HardwareError) -> Self {
        AppError::new(
            ErrorCode::HardwareDetectionFailed,
            "Hardware detection failed",
        )
        .with_details(err.to_string())
    }
}

impl From<StorageError> for AppError {
    fn from(err: StorageError) -> Self {
        match err {
            StorageError::Io(_) => AppError::new(ErrorCode::Io, "Storage I/O failed"),
            StorageError::Invalid(_) => AppError::new(ErrorCode::InvalidInput, "Invalid value"),
            _ => AppError::new(ErrorCode::Database, "Database operation failed"),
        }
        .with_details(err.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_code_as_variant_name() {
        let err = AppError::new(ErrorCode::OutOfMemory, "oom").with_details("x");
        let json = serde_json::to_value(&err).unwrap();
        assert_eq!(json["code"], "OutOfMemory");
        assert_eq!(json["message"], "oom");
        assert_eq!(json["details"], "x");
    }

    #[test]
    fn storage_errors_map_to_codes() {
        let e: AppError = StorageError::Invalid("bad".into()).into();
        assert_eq!(e.code, ErrorCode::InvalidInput);
        let e: AppError = StorageError::Json(serde_json::from_str::<u8>("x").unwrap_err()).into();
        assert_eq!(e.code, ErrorCode::Database);
    }
}
