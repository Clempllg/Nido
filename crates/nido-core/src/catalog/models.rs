//! Catalog DTOs shared with the frontend (SPEC §4.4, §5.3).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::estimate::{Estimate, Quant, VariantInput};

/// One page of results with an opaque cursor for the next one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct Page<T> {
    /// Items of this page.
    pub items: Vec<T>,
    /// Cursor to pass to the next request, `None` on the last page.
    pub next_cursor: Option<String>,
    /// True when the data comes from an expired cache because Hugging Face is unreachable.
    pub stale: bool,
}

/// Sort order of a search (the "Best fit" sort is applied by the frontend on loaded items).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum SearchSort {
    /// Most downloaded first.
    #[default]
    Downloads,
    /// Trending first.
    Trending,
    /// Most recently updated first.
    Updated,
}

impl SearchSort {
    /// The Hugging Face `sort` parameter.
    pub fn hf_param(self) -> &'static str {
        match self {
            Self::Downloads => "downloads",
            Self::Trending => "trendingScore",
            Self::Updated => "lastModified",
        }
    }
}

/// Model format used to filter Hugging Face repositories.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum ModelFormat {
    /// GGUF models for Nido's llama.cpp runtime.
    #[default]
    Gguf,
    /// MLX models for discovery.
    Mlx,
}

impl ModelFormat {
    pub(super) fn hf_filter(self) -> &'static str {
        match self {
            Self::Gguf => "gguf",
            Self::Mlx => "mlx",
        }
    }
}

/// Parameters of `search_models`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, rename_all = "camelCase")]
pub struct SearchQuery {
    /// Model format. Defaults to GGUF.
    pub format: ModelFormat,
    /// Free text.
    pub query: String,
    /// Sort order.
    pub sort: SearchSort,
    /// Optional Hugging Face `pipeline_tag` filter (e.g. `text-generation`).
    pub task: Option<String>,
    /// Cursor returned by the previous page.
    pub cursor: Option<String>,
    /// Page size (default 30, max 100).
    pub limit: Option<u32>,
}

/// A repository in a list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ModelSummary {
    /// `author/name`.
    pub repo_id: String,
    /// Namespace.
    pub author: String,
    /// Repository name without the namespace.
    pub name: String,
    /// Download count.
    #[ts(type = "number")]
    pub downloads: u64,
    /// Like count.
    #[ts(type = "number")]
    pub likes: u64,
    /// ISO 8601 date of the last update.
    pub last_modified: String,
    /// Hugging Face tags.
    pub tags: Vec<String>,
    /// Hugging Face pipeline tag.
    pub pipeline_tag: Option<String>,
    /// True when the repository needs an accepted license (`gated` is `"auto"` or `"manual"`).
    pub gated: bool,
    /// Parameter count label parsed from the repository name, e.g. `8B`.
    pub size_label: Option<String>,
    /// Parameter count in billions parsed from the repository name.
    pub size_billions: Option<f64>,
}

/// One `.gguf` file of a repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct GgufFile {
    /// Path inside the repository.
    pub path: String,
    /// Size in bytes.
    #[ts(type = "number")]
    pub size: u64,
    /// SHA-256 from LFS, when available.
    pub sha256: Option<String>,
    /// `(index, total)` for split models.
    pub split: Option<(u32, u32)>,
}

/// A quantization with all its files (split parts merged).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct QuantVariant {
    /// Quantization.
    pub quant: Quant,
    /// Files sorted by path; for split models, part 1 first.
    pub files: Vec<GgufFile>,
    /// Sum of file sizes.
    #[ts(type = "number")]
    pub total_size: u64,
}

impl QuantVariant {
    /// The file whose header holds the metadata (part 1 for split models).
    pub fn metadata_file(&self) -> Option<&GgufFile> {
        self.files.first()
    }

    /// Conversion for [`crate::estimate::best_variant`].
    pub fn as_variant_input(&self) -> VariantInput {
        VariantInput {
            quant: self.quant.clone(),
            weights_bytes: self.total_size,
        }
    }
}

/// Full details of a repository.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ModelDetails {
    /// List-level information.
    pub summary: ModelSummary,
    /// README without the YAML front matter.
    pub readme_markdown: Option<String>,
    /// License identifier from the model card.
    pub license: Option<String>,
    /// Quantizations, split parts merged.
    pub variants: Vec<QuantVariant>,
    /// Base model (`cardData.base_model`), used to deduplicate recommendations.
    pub base_model: Option<String>,
    /// Total parameter count from the `gguf` summary field, when available.
    #[ts(type = "number | null")]
    pub parameter_count: Option<u64>,
    /// Architecture from the `gguf` summary field, when available.
    pub architecture: Option<String>,
    /// Maximum context length from the `gguf` summary field, when available.
    pub context_length: Option<u32>,
    /// True when served from an expired cache because Hugging Face is unreachable.
    pub stale: bool,
}

/// Estimate of one variant, with a flag for the best one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct VariantEstimate {
    /// Quantization.
    pub quant: Quant,
    /// Memory, speed and rating at the requested context length.
    pub estimate: Estimate,
    /// True for the variant [`crate::estimate::best_variant`] picks.
    pub recommended: bool,
}

/// Result of `quick_rating` (SPEC §6.7).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct QuickRating {
    /// Repository the rating is for.
    pub repo_id: String,
    /// Best variant (highest quality rated Good, else Fair, else the smallest one).
    pub quant: Option<Quant>,
    /// Estimate of that variant; `is_approximate` is true unless GGUF metadata was cached.
    pub estimate: Option<Estimate>,
    /// True when the repository has no usable GGUF variant.
    pub no_variants: bool,
}

/// Identifier of a recommendation section; the frontend maps it to a title.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum SectionId {
    /// Top picks overall.
    BestForThisMac,
    /// Small and quick models.
    FastAndLight,
    /// Coding models.
    Coding,
    /// Largest models that still fit.
    MostCapable,
}

/// One recommended repository with its best variant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct RecommendedModel {
    /// Repository summary.
    pub summary: ModelSummary,
    /// Best variant for this Mac.
    pub quant: Quant,
    /// Its estimate.
    pub estimate: Estimate,
}

/// A titled group of recommendations.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct RecommendationSection {
    /// Section identifier.
    pub id: SectionId,
    /// Models, best first.
    pub items: Vec<RecommendedModel>,
    /// True when served from an expired cache because Hugging Face is unreachable.
    pub stale: bool,
}
