//! Typed GGUF metadata extracted from the raw header.

use serde::{Deserialize, Serialize};

use super::reader::{GgufValue, RawHeader};
use super::GgufError;

/// The metadata Nido needs to estimate memory use (SPEC §4.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GgufMetadata {
    /// `general.architecture`
    pub architecture: String,
    /// `general.name`
    pub name: Option<String>,
    /// `general.size_label`, e.g. "8B"
    pub size_label: Option<String>,
    /// `general.file_type`
    pub file_type: Option<u32>,
    /// `{arch}.context_length`
    pub context_length: Option<u32>,
    /// `{arch}.block_count`
    pub block_count: u32,
    /// `{arch}.embedding_length`
    pub embedding_length: u32,
    /// `{arch}.attention.head_count`
    pub head_count: u32,
    /// `{arch}.attention.head_count_kv` (defaults to `head_count`)
    pub head_count_kv: u32,
    /// `{arch}.attention.key_length`
    pub key_length: Option<u32>,
    /// `{arch}.attention.value_length`
    pub value_length: Option<u32>,
    /// `{arch}.attention.sliding_window`
    pub sliding_window: Option<u32>,
    /// Whether `tokenizer.chat_template` was seen.
    ///
    /// The tokenizer keys follow the architecture keys and are not read (early stop), so this
    /// is only reliable when the whole header was parsed; it is `false` otherwise.
    pub has_chat_template: bool,
}

impl GgufMetadata {
    /// Extracts typed metadata from a raw header.
    ///
    /// Per-layer arrays (e.g. hybrid models with a different `head_count_kv` per layer) are
    /// reduced to their maximum, which keeps KV estimates conservative.
    pub fn from_header(header: &RawHeader) -> Result<Self, GgufError> {
        let e = &header.entries;
        let architecture = e
            .get("general.architecture")
            .and_then(GgufValue::as_str)
            .ok_or_else(|| GgufError::MissingKey("general.architecture".into()))?
            .to_string();
        let arch_key = |suffix: &str| format!("{architecture}.{suffix}");
        let get_u32 = |key: &str| -> Option<u32> { e.get(key).and_then(value_as_u32) };
        let require = |suffix: &str| -> Result<u32, GgufError> {
            let key = arch_key(suffix);
            get_u32(&key).ok_or(GgufError::MissingKey(key))
        };

        let head_count = require("attention.head_count")?;
        let head_count_kv = get_u32(&arch_key("attention.head_count_kv")).unwrap_or(head_count);
        Ok(Self {
            name: e
                .get("general.name")
                .and_then(GgufValue::as_str)
                .map(str::to_string),
            size_label: e
                .get("general.size_label")
                .and_then(GgufValue::as_str)
                .map(str::to_string),
            file_type: get_u32("general.file_type"),
            context_length: get_u32(&arch_key("context_length")),
            block_count: require("block_count")?,
            embedding_length: require("embedding_length")?,
            head_count,
            head_count_kv,
            key_length: get_u32(&arch_key("attention.key_length")),
            value_length: get_u32(&arch_key("attention.value_length")),
            sliding_window: get_u32(&arch_key("attention.sliding_window")),
            has_chat_template: e.contains_key("tokenizer.chat_template"),
            architecture,
        })
    }
}

/// Integer value as `u32`; arrays of integers are reduced to their maximum.
fn value_as_u32(v: &GgufValue) -> Option<u32> {
    match v {
        GgufValue::Array(items) => items
            .iter()
            .filter_map(GgufValue::as_u64)
            .max()
            .and_then(|n| u32::try_from(n).ok()),
        other => other.as_u64().and_then(|n| u32::try_from(n).ok()),
    }
}
