//! KV cache and overhead estimates.

use serde::{Deserialize, Serialize};

use crate::gguf::GgufMetadata;

use super::EstimateError;

/// Fixed overhead part: compute buffers and runtime (1 GiB).
pub const OVERHEAD_BASE_BYTES: u64 = 1024 * 1024 * 1024;
/// Proportional overhead: 1/20 = 5 % of the weights.
pub const OVERHEAD_WEIGHTS_DIVISOR: u64 = 20;

/// KV cache element type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum KvCacheType {
    /// 16-bit floats (the only option in v1).
    #[default]
    F16,
}

impl KvCacheType {
    /// Bytes per cache element.
    pub fn bytes_per_elem(self) -> u64 {
        match self {
            Self::F16 => 2,
        }
    }
}

/// Context length used for the estimate: the requested one clamped to the model maximum.
pub fn effective_context(metadata: &GgufMetadata, requested: u32) -> u32 {
    match metadata.context_length {
        Some(max) if max > 0 => requested.min(max),
        _ => requested,
    }
}

/// KV cache size:
/// `block_count x head_count_kv x context x (head_dim_k + head_dim_v) x bytes_per_elem`.
///
/// This is an approximation: sliding-window and hybrid architectures use less memory than
/// estimated, so the result is conservative for them.
pub fn kv_cache_bytes(
    metadata: &GgufMetadata,
    context_length: u32,
    kv_type: KvCacheType,
) -> Result<u64, EstimateError> {
    if metadata.head_count == 0 {
        return Err(EstimateError::InvalidMetadata("head_count is 0".into()));
    }
    let head_dim_k = metadata
        .key_length
        .unwrap_or(metadata.embedding_length / metadata.head_count);
    let head_dim_v = metadata.value_length.unwrap_or(head_dim_k);
    let elems = u128::from(metadata.block_count)
        * u128::from(metadata.head_count_kv)
        * u128::from(context_length)
        * (u128::from(head_dim_k) + u128::from(head_dim_v));
    u64::try_from(elems * u128::from(kv_type.bytes_per_elem()))
        .map_err(|_| EstimateError::InvalidMetadata("KV cache size overflows u64".into()))
}

/// Runtime overhead: `1 GiB + 5 %` of the weights.
pub fn overhead_bytes(weights_bytes: u64) -> u64 {
    OVERHEAD_BASE_BYTES.saturating_add(weights_bytes / OVERHEAD_WEIGHTS_DIVISOR)
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn meta(
        block_count: u32,
        embedding_length: u32,
        head_count: u32,
        head_count_kv: u32,
    ) -> GgufMetadata {
        GgufMetadata {
            architecture: "llama".into(),
            name: None,
            size_label: None,
            file_type: None,
            context_length: Some(131_072),
            block_count,
            embedding_length,
            head_count,
            head_count_kv,
            key_length: None,
            value_length: None,
            sliding_window: None,
            has_chat_template: false,
        }
    }

    #[test]
    fn llama_3_1_8b_at_8k() {
        // 32 layers, 8 KV heads, head_dim 128: 32*8*8192*(128+128)*2 = 1 GiB exactly.
        let m = meta(32, 4096, 32, 8);
        assert_eq!(kv_cache_bytes(&m, 8192, KvCacheType::F16).unwrap(), 1 << 30);
    }

    #[test]
    fn qwen2_5_0_5b_matches_real_fixture_values() {
        // 24 layers, 14 heads, 2 KV heads, embedding 896 -> head_dim 64.
        let m = meta(24, 896, 14, 2);
        assert_eq!(
            kv_cache_bytes(&m, 8192, KvCacheType::F16).unwrap(),
            24 * 2 * 8192 * 128 * 2
        );
    }

    #[test]
    fn explicit_key_and_value_lengths_win() {
        let mut m = meta(42, 3584, 16, 8);
        m.key_length = Some(256);
        m.value_length = Some(128);
        assert_eq!(
            kv_cache_bytes(&m, 1000, KvCacheType::F16).unwrap(),
            42 * 8 * 1000 * (256 + 128) * 2
        );
        // Value length defaults to the key length.
        m.value_length = None;
        assert_eq!(
            kv_cache_bytes(&m, 1000, KvCacheType::F16).unwrap(),
            42 * 8 * 1000 * 512 * 2
        );
    }

    #[test]
    fn zero_heads_is_an_error() {
        let m = meta(1, 64, 0, 0);
        assert!(kv_cache_bytes(&m, 10, KvCacheType::F16).is_err());
    }

    #[test]
    fn overhead_is_1gib_plus_5_percent() {
        assert_eq!(overhead_bytes(0), 1 << 30);
        assert_eq!(overhead_bytes(20_000_000_000), (1 << 30) + 1_000_000_000);
    }

    #[test]
    fn context_is_clamped_to_model_max() {
        let mut m = meta(1, 64, 1, 1);
        m.context_length = Some(4096);
        assert_eq!(effective_context(&m, 8192), 4096);
        assert_eq!(effective_context(&m, 2048), 2048);
        m.context_length = None;
        assert_eq!(effective_context(&m, 8192), 8192);
    }
}
