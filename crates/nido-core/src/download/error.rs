//! Errors of the download manager and their mapping to [`AppError`].

use crate::error::{AppError, ErrorCode};
use crate::gguf::GgufError;
use crate::storage::StorageError;

/// Errors raised by the download manager.
#[derive(Debug, thiserror::Error)]
pub enum DownloadError {
    /// Not enough free space for the download.
    #[error("not enough disk space: {needed} bytes needed, {available} available")]
    InsufficientDiskSpace {
        /// Bytes required (including the safety margin).
        needed: u64,
        /// Bytes available on the volume.
        available: u64,
    },
    /// A file does not match the SHA-256 published by Hugging Face.
    #[error("checksum mismatch for `{path}`")]
    ChecksumMismatch {
        /// Repository path of the file.
        path: String,
    },
    /// Unexpected HTTP status.
    #[error("unexpected HTTP status {0}")]
    Http(u16),
    /// A classified Hugging Face response.
    #[error(transparent)]
    Hf(#[from] crate::catalog::hf_client::HfResponseError),
    /// A large file request was rejected by the server.
    #[error("large_file_rejected")]
    LargeFileRejected,
    /// Transport failure (connection, DNS, timeout).
    #[error("network error: {0}")]
    Network(String),
    /// The connection ended before the file was complete.
    #[error("connection closed after {received} of {expected} bytes")]
    Truncated {
        /// Bytes of the file received so far.
        received: u64,
        /// Expected size.
        expected: u64,
    },
    /// The server answered something the manager cannot use.
    #[error("protocol error: {0}")]
    Protocol(String),
    /// The server ignored or rejected a `Range` request; the file restarts from zero.
    #[error("range not honoured, restarting the file")]
    RestartFile,
    /// The signed download URL was refused (401/403/410); resolving again gives a new one.
    #[error("signed download URL expired")]
    SignedUrlExpired,
    /// The repository no longer matches what was listed or what the job was pinned to.
    #[error("repository changed: {0}")]
    RevisionChanged(String),
    /// File system failure.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    /// Database failure.
    #[error(transparent)]
    Storage(#[from] StorageError),
    /// The downloaded file is not a readable GGUF.
    #[error(transparent)]
    Gguf(#[from] GgufError),
    /// A request carried an invalid value.
    #[error("{0}")]
    InvalidInput(String),
    /// The job does not exist.
    #[error("download `{0}` not found")]
    NotFound(String),
    /// The operation does not apply to the job in its current state.
    #[error("{0}")]
    InvalidState(String),
    /// A background task failed.
    #[error("task failed: {0}")]
    Task(String),
}

impl DownloadError {
    /// Whether retrying (resuming the file) may succeed.
    pub fn is_retryable(&self) -> bool {
        match self {
            Self::Network(_)
            | Self::Truncated { .. }
            | Self::RestartFile
            | Self::SignedUrlExpired => true,
            Self::Hf(
                crate::catalog::hf_client::HfResponseError::RateLimited
                | crate::catalog::hf_client::HfResponseError::Status(500..=599),
            ) => true,
            Self::Http(s) => *s == 429 || *s >= 500,
            _ => false,
        }
    }
}

impl From<reqwest::Error> for DownloadError {
    fn from(e: reqwest::Error) -> Self {
        // Strip the URL: it is never needed and keeps messages free of signed CDN links.
        Self::Network(e.without_url().to_string())
    }
}

impl From<crate::catalog::HfError> for DownloadError {
    fn from(e: crate::catalog::HfError) -> Self {
        use crate::catalog::hf_client::HfResponseError as H;
        use crate::catalog::HfError as E;
        match e {
            E::Response(H::Status(s)) | E::Status(s) => Self::Http(s),
            E::Response(reason) => Self::Hf(reason),
            E::RateLimited => Self::Hf(H::RateLimited),
            E::Offline(m) => Self::Network(m),
            E::Network(e) => e.into(),
            E::NotFound(_) => Self::Hf(H::NotFound),
            E::Unauthorized(_) => Self::Hf(H::Unauthorized),
            E::Parse(m) => Self::Protocol(m),
        }
    }
}

impl From<DownloadError> for AppError {
    fn from(err: DownloadError) -> Self {
        let details = err.to_string();
        let (code, message) = match &err {
            DownloadError::InsufficientDiskSpace { .. } => (
                ErrorCode::InsufficientDiskSpace,
                "Not enough free disk space",
            ),
            DownloadError::ChecksumMismatch { .. } => (
                ErrorCode::ChecksumMismatch,
                "The downloaded file is corrupted",
            ),
            DownloadError::Hf(reason) => {
                use crate::catalog::hf_client::HfResponseError as H;
                match reason {
                    H::Gated => (ErrorCode::HfGated, "Repository requires access"),
                    H::Unavailable => (
                        ErrorCode::HfUnavailable,
                        "Repository unavailable or private",
                    ),
                    H::NotFound => (ErrorCode::NotFound, "File not found"),
                    H::Disabled => (ErrorCode::HfDisabled, "Repository is disabled"),
                    H::Egress => (ErrorCode::HfEgressLimit, "Repository egress limit reached"),
                    H::Unauthorized => (ErrorCode::HfUnauthorized, "Hugging Face denied access"),
                    H::RateLimited => (ErrorCode::HfRateLimited, "Hugging Face rate limit reached"),
                    H::Status(_) => (ErrorCode::DownloadFailed, "The download failed"),
                }
            }
            DownloadError::Http(401) => (
                ErrorCode::HfUnauthorized,
                "Hugging Face denied access to this file",
            ),
            DownloadError::Http(403) => (ErrorCode::HfGated, "This repository requires access"),
            DownloadError::Http(404) => (ErrorCode::NotFound, "File not found"),
            DownloadError::Http(429) => {
                (ErrorCode::HfRateLimited, "Hugging Face rate limit reached")
            }
            DownloadError::Network(_) => {
                (ErrorCode::NetworkUnavailable, "Hugging Face is unreachable")
            }
            DownloadError::LargeFileRejected
            | DownloadError::Http(_)
            | DownloadError::Truncated { .. }
            | DownloadError::Protocol(_)
            | DownloadError::SignedUrlExpired
            | DownloadError::RevisionChanged(_)
            | DownloadError::RestartFile => (ErrorCode::DownloadFailed, "The download failed"),
            DownloadError::Io(_) => (ErrorCode::Io, "File operation failed"),
            DownloadError::Storage(e) => return AppError::from_storage_ref(e, details),
            DownloadError::Gguf(_) => (ErrorCode::InvalidGguf, "The file is not a valid GGUF"),
            DownloadError::InvalidInput(_) | DownloadError::InvalidState(_) => {
                (ErrorCode::InvalidInput, "Invalid download request")
            }
            DownloadError::NotFound(_) => (ErrorCode::NotFound, "Download not found"),
            DownloadError::Task(_) => (ErrorCode::Unknown, "Background task failed"),
        };
        AppError::new(code, message).with_details(details)
    }
}

impl AppError {
    fn from_storage_ref(err: &StorageError, details: String) -> AppError {
        let code = match err {
            StorageError::Io(_) => ErrorCode::Io,
            StorageError::Invalid(_) => ErrorCode::InvalidInput,
            _ => ErrorCode::Database,
        };
        AppError::new(code, "Database operation failed").with_details(details)
    }
}
