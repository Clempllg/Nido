//! Download DTOs shared with the frontend (SPEC §4.5, §5.3).

use std::fmt;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::catalog::GgufFile;
use crate::error::AppError;
use crate::estimate::Quant;

/// Identifier of a download job.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[ts(export, type = "string")]
pub struct JobId(pub String);

impl fmt::Display for JobId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Lifecycle of a download job.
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
pub enum DownloadState {
    /// Waiting for a free slot.
    Queued,
    /// Transferring.
    Downloading {
        /// Bytes received so far, all files included.
        #[ts(type = "number")]
        downloaded: u64,
        /// Total bytes of all files.
        #[ts(type = "number")]
        total: u64,
        /// Smoothed transfer speed.
        bytes_per_second: f64,
    },
    /// Paused by the user, or restored after the app was quit.
    Paused {
        /// Bytes kept on disk.
        #[ts(type = "number")]
        downloaded: u64,
        /// Total bytes of all files.
        #[ts(type = "number")]
        total: u64,
    },
    /// Checking SHA-256 digests and installing.
    Verifying,
    /// Installed.
    Completed,
    /// Stopped by an error; `resume_download` retries.
    Failed {
        /// What went wrong.
        error: AppError,
    },
    /// Cancelled by the user (the job is removed right after).
    Cancelled,
}

impl DownloadState {
    /// True while a worker is (or will be) running for the job.
    pub fn is_active(&self) -> bool {
        matches!(
            self,
            Self::Queued | Self::Downloading { .. } | Self::Verifying
        )
    }
}

/// One download: all files of one quantization of a repository.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct DownloadJob {
    /// Job id.
    pub id: JobId,
    /// `author/name`.
    pub repo_id: String,
    /// Quantization.
    pub quant: Quant,
    /// Files to fetch (split parts in order).
    pub files: Vec<GgufFile>,
    /// Current state.
    pub state: DownloadState,
    /// Creation time (unix ms); jobs start in this order.
    #[ts(type = "number")]
    pub created_at: i64,
}

impl DownloadJob {
    /// Sum of the file sizes.
    pub fn total_bytes(&self) -> u64 {
        self.files
            .iter()
            .fold(0, |t, f| u64::saturating_add(t, f.size))
    }

    /// Id of the installed model this job produces (`<repo_id>:<quant>`).
    pub fn model_id(&self) -> String {
        crate::models::model_id(&self.repo_id, &self.quant)
    }
}

/// Change notification pushed to subscribers.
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
pub enum DownloadEvent {
    /// A job was created or changed.
    Updated {
        /// The new snapshot.
        job: DownloadJob,
    },
    /// A job was removed (cancelled or dismissed).
    Removed {
        /// Id of the removed job.
        id: JobId,
    },
}
