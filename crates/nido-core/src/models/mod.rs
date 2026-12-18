//! Installed models (SPEC §4.5, §6.7): records, service, disk usage.

mod import;
mod service;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::estimate::{Quant, Rating};
use crate::gguf::GgufMetadata;

pub use import::{
    default_store_roots, quant_from_file_type, scan_stores, FoundModel, ImportError, ImportOutcome,
    ScanReport, StoreRoots,
};
pub use service::{
    dir_size, system_disk_space, DiskSpace, DiskSpaceFn, ModelsError, ModelsService, INCOMPLETE_DIR,
};

/// Where an installed model came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export, rename_all = "kebab-case")]
pub enum ModelSource {
    /// Downloaded by Nido into its models folder.
    Nido,
    /// Found in the Ollama store (`~/.ollama/models`).
    Ollama,
    /// Found in the LM Studio models folder.
    Lmstudio,
    /// Found in the Hugging Face cache.
    HfCache,
    /// Found in a folder chosen by the user.
    Custom,
}

impl ModelSource {
    /// Database representation.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Nido => "nido",
            Self::Ollama => "ollama",
            Self::Lmstudio => "lmstudio",
            Self::HfCache => "hf-cache",
            Self::Custom => "custom",
        }
    }

    /// Parses the database representation; unknown values count as imported (`Custom`) so that
    /// their files are never deleted.
    pub fn parse(s: &str) -> Self {
        match s {
            "nido" => Self::Nido,
            "ollama" => Self::Ollama,
            "lmstudio" => Self::Lmstudio,
            "hf-cache" => Self::HfCache,
            _ => Self::Custom,
        }
    }

    /// True for models whose files Nido does not own.
    pub fn is_imported(self) -> bool {
        self != Self::Nido
    }
}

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
    /// Where the files come from.
    pub source: ModelSource,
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
    /// Where the files come from; imported models are never deleted from disk by Nido.
    pub source: ModelSource,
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

/// A model file set found on disk that can be registered without copying it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ImportCandidate {
    /// Opaque key to pass back to import (the path of the first file).
    pub key: String,
    /// Where it was found.
    pub source: ModelSource,
    /// Human-readable name.
    pub display_name: String,
    /// `author/name` or a synthetic equivalent.
    pub repo_id: String,
    /// Quantization.
    pub quant: Quant,
    /// Number of files (more than one for split models).
    pub part_count: u32,
    /// Sum of file sizes.
    #[ts(type = "number")]
    pub total_bytes: u64,
    /// `general.architecture`.
    pub architecture: String,
    /// `general.size_label`, e.g. `8B`.
    pub size_label: Option<String>,
    /// Maximum context length of the model.
    pub context_length: Option<u32>,
    /// Rating for this Mac; `None` if hardware is unknown.
    pub rating: Option<Rating>,
    /// True when this file is already registered.
    pub already_imported: bool,
}

/// Result of scanning the known stores.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ImportScan {
    /// Models found.
    pub candidates: Vec<ImportCandidate>,
    /// `.gguf` files that could not be used.
    pub skipped: u32,
}

/// Result of an import.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ImportResult {
    /// Ids of the models registered.
    pub imported: Vec<String>,
}
