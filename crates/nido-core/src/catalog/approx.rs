//! Approximate model metadata for estimates made without reading a GGUF header
//! (quick ratings, SPEC §6.7). Results are always flagged `is_approximate`.

use super::models::QuantVariant;
use crate::estimate::Quant;
use crate::gguf::GgufMetadata;

/// `(max parameters in billions, layers, embedding, heads, kv heads, head dim)` of typical
/// dense GQA models, taken from well-known architectures (Qwen2.5 0.5B/1.5B, Llama 3.2 1B,
/// Qwen3 4B, Llama 3.1 8B, Qwen2.5 14B/32B, Llama 3.1 70B). The KV cache dominates the error,
/// and these shapes keep it realistic rather than optimistic.
const SHAPES: &[(f64, u32, u32, u32, u32, u32)] = &[
    (0.8, 24, 896, 14, 2, 64),
    (1.3, 16, 2048, 32, 8, 64),
    (2.2, 28, 1536, 12, 2, 128),
    (4.5, 36, 2560, 32, 8, 128),
    (9.5, 32, 4096, 32, 8, 128),
    (16.0, 40, 5120, 40, 8, 128),
    (36.0, 64, 5120, 40, 8, 128),
    (90.0, 80, 8192, 64, 8, 128),
    (f64::INFINITY, 96, 12288, 96, 8, 128),
];

/// Builds plausible metadata for a model of `params_billions` parameters.
pub fn approximate_metadata(params_billions: f64) -> GgufMetadata {
    let (_, layers, embedding, heads, kv_heads, head_dim) = SHAPES
        .iter()
        .copied()
        .find(|row| params_billions <= row.0)
        .unwrap_or(SHAPES[SHAPES.len() - 1]);
    GgufMetadata {
        architecture: "approximate".into(),
        name: None,
        size_label: None,
        file_type: None,
        context_length: None,
        block_count: layers,
        embedding_length: embedding,
        head_count: heads,
        head_count_kv: kv_heads,
        key_length: Some(head_dim),
        value_length: Some(head_dim),
        sliding_window: None,
        has_chat_template: false,
    }
}

/// Average bits per weight of a quantization (llama.cpp reference figures).
pub fn bits_per_weight(quant: &Quant) -> Option<f64> {
    Some(match quant.as_str() {
        "F32" => 32.0,
        "F16" | "BF16" => 16.0,
        "Q8_0" => 8.5,
        "Q6_K" | "Q6_K_L" | "Q6_K_XL" => 6.6,
        "Q5_K_M" | "Q5_K_L" | "Q5_K_XL" => 5.7,
        "Q5_K_S" | "Q5_0" | "Q5_1" => 5.5,
        "Q4_K_M" | "Q4_K_L" | "Q4_K_XL" => 4.9,
        "Q4_K_S" | "Q4_0" | "Q4_1" => 4.6,
        "IQ4_XS" | "IQ4_NL" | "MXFP4" => 4.3,
        "Q3_K_M" | "Q3_K_L" => 3.9,
        "Q3_K_S" | "IQ3_M" => 3.5,
        _ => return None,
    })
}

/// Parameter count inferred from file sizes (used when the name has no size label).
pub fn params_from_variants(variants: &[QuantVariant]) -> Option<f64> {
    variants.iter().find_map(|v| {
        let bpw = bits_per_weight(&v.quant)?;
        (v.total_size > 0).then_some(v.total_size as f64 * 8.0 / bpw / 1e9)
    })
}

/// Best available parameter count in billions: the `gguf.total` summary, then the name, then
/// the file sizes, then a neutral 7B.
pub fn infer_params_billions(
    parameter_count: Option<u64>,
    name_billions: Option<f64>,
    variants: &[QuantVariant],
) -> f64 {
    parameter_count
        .map(|p| p as f64 / 1e9)
        .or(name_billions)
        .or_else(|| params_from_variants(variants))
        .unwrap_or(7.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::models::GgufFile;

    fn variant(quant: &str, size: u64) -> QuantVariant {
        QuantVariant {
            quant: Quant::new(quant),
            total_size: size,
            files: vec![GgufFile {
                path: format!("m-{quant}.gguf"),
                size,
                sha256: None,
                split: None,
            }],
        }
    }

    #[test]
    fn shapes_grow_with_parameters() {
        let small = approximate_metadata(0.5);
        let big = approximate_metadata(70.0);
        assert_eq!(small.block_count, 24);
        assert_eq!(big.block_count, 80);
        assert!(big.embedding_length > small.embedding_length);
        assert_eq!(approximate_metadata(500.0).block_count, 96);
    }

    #[test]
    fn llama_8b_shape_matches_the_real_kv_cache() {
        // Llama 3.1 8B at 8192 ctx: 32 layers x 8 kv heads x 8192 x 256 x 2 bytes = 1 GiB.
        let m = approximate_metadata(8.0);
        let kv =
            crate::estimate::kv_cache_bytes(&m, 8192, crate::estimate::KvCacheType::F16).unwrap();
        assert_eq!(kv, 1024 * 1024 * 1024);
    }

    #[test]
    fn params_from_sizes() {
        // 4.92 GB of Q4_K_M at 4.9 bpw is about 8 B parameters.
        let p = params_from_variants(&[variant("Q4_K_M", 4_900_000_000)]).unwrap();
        assert!((p - 8.0).abs() < 0.1, "{p}");
        assert_eq!(params_from_variants(&[variant("Q2_K", 100)]), None);
    }

    #[test]
    fn inference_order() {
        assert_eq!(
            infer_params_billions(Some(3_000_000_000), Some(9.0), &[]),
            3.0
        );
        assert_eq!(infer_params_billions(None, Some(9.0), &[]), 9.0);
        assert_eq!(infer_params_billions(None, None, &[]), 7.0);
    }
}
