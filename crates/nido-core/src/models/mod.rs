//! Installed models (SPEC §4.5, §6.7): records, service, disk usage.

mod service;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::estimate::{Quant, Rating};
use crate::gguf::GgufMetadata;

pub use service::{
    dir_size, system_disk_space, DiskSpace, DiskSpaceFn, ModelsError, ModelsService, INCOMPLETE_DIR,
};

/// Id of an installed model: `<repo_id>:<quant>`.
pub fn model_id(repo_id: &str, quant: &Quant) -> String {
    format!("{repo_id}:{quant}")
}

/// One file of an installed model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct InstalledFile {
    /// Absolute path of the file on disk.
    pub path: String,
    /// Size in bytes.
    #[ts(type = "number")]
    pub size: u64,
    /// SHA-256 recorded by Hugging Face, when available.
    pub sha256: Option<String>,
}

/// A row of `installed_models`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledRecord {
    /// `<repo_id>:<quant>`.
    pub id: String,
    /// `author/name`.
    pub repo_id: String,
    /// Quantization.
    pub quant: Quant,
    /// Human-readable name.
    pub display_name: String,
    /// Files on disk (part 1 first).
    pub files: Vec<InstalledFile>,
    /// Sum of file sizes.
    pub total_bytes: u64,
    /// Header metadata read from the first file.
    pub metadata: GgufMetadata,
    /// False when files are missing on disk.
    pub available: bool,
    /// Install time (unix ms).
    pub installed_at: i64,
    /// Last time the model was used in a chat (unix ms).
    pub last_used_at: Option<i64>,
}

/// An installed model as shown in the UI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct InstalledModel {
    /// `<repo_id>:<quant>`.
    pub id: String,
    /// `author/name`.
    pub repo_id: String,
    /// Quantization.
    pub quant: Quant,
    /// Human-readable name.
    pub display_name: String,
    /// Files on disk.
    pub files: Vec<InstalledFile>,
    /// Sum of file sizes.
    #[ts(type = "number")]
    pub total_bytes: u64,
    /// `general.architecture`.
    pub architecture: String,
    /// `general.size_label`, e.g. `8B`.
    pub size_label: Option<String>,
    /// Maximum context length of the model.
    pub context_length: Option<u32>,
    /// False when files are missing on disk.
    pub available: bool,
    /// Install time (unix ms).
    #[ts(type = "number")]
    pub installed_at: i64,
    /// Last use (unix ms).
    #[ts(type = "number | null")]
    pub last_used_at: Option<i64>,
    /// Rating for this Mac at the default estimate context; `None` if hardware is unknown.
    pub rating: Option<Rating>,
    /// Whether the model's chat template has a thinking switch (`enable_thinking`).
    pub supports_thinking: bool,
}

/// The live estimate of one installed model (model picker).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct InstalledEstimate {
    /// Installed model id.
    pub model_id: String,
    /// Estimate against the live memory budget.
    pub estimate: crate::estimate::Estimate,
}

/// Disk usage of the models folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct DiskUsage {
    /// Models folder.
    pub directory: String,
    /// Bytes used by installed models.
    #[ts(type = "number")]
    pub models_bytes: u64,
    /// Bytes used by incomplete downloads (`.downloads`).
    #[ts(type = "number")]
    pub incomplete_bytes: u64,
    /// Free bytes on the volume holding the folder.
    #[ts(type = "number")]
    pub free_bytes: u64,
    /// Total bytes of that volume.
    #[ts(type = "number")]
    pub total_bytes: u64,
}
