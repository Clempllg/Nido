//! Memory, speed and rating estimates (SPEC §4.3).

mod memory;
mod quant;
mod rating;
mod speed;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::gguf::GgufMetadata;

pub use memory::{
    effective_context, kv_cache_bytes, overhead_bytes, KvCacheType, OVERHEAD_BASE_BYTES,
    OVERHEAD_WEIGHTS_DIVISOR,
};
pub use quant::Quant;
pub use rating::{
    rate, Rating, FAIR_MAX_MEMORY_PERCENT, FAIR_MIN_TPS, GOOD_MAX_MEMORY_PERCENT, GOOD_MIN_TPS,
};
pub use speed::{tokens_per_second, EFFICIENCY};

/// Default context length used for estimates.
pub const DEFAULT_CONTEXT_LENGTH: u32 = 8192;

/// Errors raised by estimates.
#[derive(Debug, thiserror::Error)]
pub enum EstimateError {
    /// The metadata cannot be used for an estimate.
    #[error("invalid model metadata: {0}")]
    InvalidMetadata(String),
}

/// Model-side inputs of an estimate.
#[derive(Debug, Clone, Copy)]
pub struct EstimateInput<'a> {
    /// GGUF metadata (part 1 for split models).
    pub metadata: &'a GgufMetadata,
    /// Sum of all GGUF parts.
    pub weights_bytes: u64,
    /// Requested context length (default 8192), clamped to the model maximum.
    pub context_length: u32,
    /// KV cache element type.
    pub kv_cache_type: KvCacheType,
    /// True when the metadata was guessed rather than read from the file (SPEC §6.7).
    ///
    /// Added to the spec's struct so that `Estimate::is_approximate` has a source.
    pub is_approximate: bool,
}

/// Machine-side inputs of an estimate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EstimateEnv {
    /// Memory budget in bytes (usable or effective, see SPEC §4.1).
    pub budget_bytes: u64,
    /// Memory bandwidth in GB/s, `None` if unknown.
    pub bandwidth_gbps: Option<f64>,
}

/// Result of an estimate.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct Estimate {
    /// Weights size.
    #[ts(type = "number")]
    pub weights_bytes: u64,
    /// KV cache size.
    #[ts(type = "number")]
    pub kv_cache_bytes: u64,
    /// Runtime overhead.
    #[ts(type = "number")]
    pub overhead_bytes: u64,
    /// Sum of the three above.
    #[ts(type = "number")]
    pub total_bytes: u64,
    /// Budget the estimate was rated against.
    #[ts(type = "number")]
    pub budget_bytes: u64,
    /// `total / budget`.
    pub memory_ratio: f32,
    /// Estimated decode speed.
    pub tokens_per_second: Option<f32>,
    /// Resulting rating.
    pub rating: Rating,
    /// True when the metadata was guessed.
    pub is_approximate: bool,
    /// Context length actually used (after clamping).
    pub context_length: u32,
}

/// Computes the estimate for one model file set.
pub fn estimate(input: &EstimateInput<'_>, env: &EstimateEnv) -> Result<Estimate, EstimateError> {
    let context_length = effective_context(input.metadata, input.context_length);
    let kv = kv_cache_bytes(input.metadata, context_length, input.kv_cache_type)?;
    let overhead = overhead_bytes(input.weights_bytes);
    let total = input
        .weights_bytes
        .saturating_add(kv)
        .saturating_add(overhead);
    let tps = tokens_per_second(env.bandwidth_gbps, input.weights_bytes);
    let memory_ratio = if env.budget_bytes == 0 {
        f32::INFINITY
    } else {
        (total as f64 / env.budget_bytes as f64) as f32
    };
    Ok(Estimate {
        weights_bytes: input.weights_bytes,
        kv_cache_bytes: kv,
        overhead_bytes: overhead,
        total_bytes: total,
        budget_bytes: env.budget_bytes,
        memory_ratio,
        tokens_per_second: tps,
        rating: rate(total, env.budget_bytes, tps),
        is_approximate: input.is_approximate,
        context_length,
    })
}

/// A downloadable variant of a model, as input to [`best_variant`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariantInput {
    /// Quantization of the variant.
    pub quant: Quant,
    /// Total size of all parts.
    pub weights_bytes: u64,
}

/// Picks the highest-quality recommendable variant rated `Good`; if none, the highest `Fair`.
///
/// Returns the index into `variants` and its estimate. Variants below `Q3_K_S` (or with an
/// unranked quant) are never recommended. Ties on quality go to the larger file.
pub fn best_variant(
    metadata: &GgufMetadata,
    variants: &[VariantInput],
    context_length: u32,
    kv_cache_type: KvCacheType,
    env: &EstimateEnv,
) -> Result<Option<(usize, Estimate)>, EstimateError> {
    let mut best: [Option<(usize, Estimate)>; 2] = [None, None]; // [Good, Fair]
    for (i, v) in variants.iter().enumerate() {
        let Some(rank) = v.quant.quality_rank() else {
            continue;
        };
        let est = estimate(
            &EstimateInput {
                metadata,
                weights_bytes: v.weights_bytes,
                context_length,
                kv_cache_type,
                is_approximate: false,
            },
            env,
        )?;
        let slot = match est.rating {
            Rating::Good => 0,
            Rating::Fair => 1,
            _ => continue,
        };
        let better = match &best[slot] {
            None => true,
            Some((j, _)) => {
                let cur = &variants[*j];
                let cur_rank = cur.quant.quality_rank().unwrap_or(0);
                (rank, v.weights_bytes) > (cur_rank, cur.weights_bytes)
            }
        };
        if better {
            best[slot] = Some((i, est));
        }
    }
    let [good, fair] = best;
    Ok(good.or(fair))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1024 * 1024 * 1024;

    fn meta() -> GgufMetadata {
        GgufMetadata {
            architecture: "llama".into(),
            name: None,
            size_label: None,
            file_type: None,
            context_length: Some(131_072),
            block_count: 32,
            embedding_length: 4096,
            head_count: 32,
            head_count_kv: 8,
            key_length: None,
            value_length: None,
            sliding_window: None,
            has_chat_template: false,
        }
    }

    fn input(m: &GgufMetadata, weights: u64, ctx: u32) -> EstimateInput<'_> {
        EstimateInput {
            metadata: m,
            weights_bytes: weights,
            context_length: ctx,
            kv_cache_type: KvCacheType::F16,
            is_approximate: false,
        }
    }

    #[test]
    fn breakdown_adds_up() {
        let m = meta();
        let env = EstimateEnv {
            budget_bytes: 24 * GIB,
            bandwidth_gbps: Some(150.0),
        };
        let e = estimate(&input(&m, 5_000_000_000, 8192), &env).unwrap();
        assert_eq!(e.kv_cache_bytes, GIB);
        assert_eq!(e.overhead_bytes, GIB + 250_000_000);
        assert_eq!(e.total_bytes, 5_000_000_000 + GIB + GIB + 250_000_000);
        assert_eq!(e.context_length, 8192);
        let tps = e.tokens_per_second.unwrap();
        assert!((tps - 19.5).abs() < 1e-3, "{tps}"); // 150e9/5e9*0.65
        assert!((e.memory_ratio - (e.total_bytes as f64 / (24 * GIB) as f64) as f32).abs() < 1e-6);
        assert_eq!(
            e.rating,
            Rating::Fair,
            "19.5 tps is below the Good threshold"
        );
        assert!(!e.is_approximate);
    }

    #[test]
    fn context_is_clamped() {
        let mut m = meta();
        m.context_length = Some(4096);
        let env = EstimateEnv {
            budget_bytes: 24 * GIB,
            bandwidth_gbps: None,
        };
        let e = estimate(&input(&m, GIB, 8192), &env).unwrap();
        assert_eq!(e.context_length, 4096);
        assert_eq!(e.kv_cache_bytes, GIB / 2);
    }

    #[test]
    fn unknown_bandwidth_rates_by_memory_only() {
        let m = meta();
        let env = EstimateEnv {
            budget_bytes: 100 * GIB,
            bandwidth_gbps: None,
        };
        let e = estimate(&input(&m, 5 * GIB, 8192), &env).unwrap();
        assert_eq!(e.tokens_per_second, None);
        assert_eq!(e.rating, Rating::Good);
    }

    #[test]
    fn wont_fit_and_zero_budget() {
        let m = meta();
        let env = EstimateEnv {
            budget_bytes: 4 * GIB,
            bandwidth_gbps: Some(400.0),
        };
        assert_eq!(
            estimate(&input(&m, 8 * GIB, 8192), &env).unwrap().rating,
            Rating::WontFit
        );
        let zero = EstimateEnv {
            budget_bytes: 0,
            bandwidth_gbps: None,
        };
        let e = estimate(&input(&m, GIB, 8192), &zero).unwrap();
        assert_eq!(e.rating, Rating::WontFit);
        assert!(e.memory_ratio.is_infinite());
    }

    #[test]
    fn approximate_flag_is_propagated() {
        let m = meta();
        let env = EstimateEnv {
            budget_bytes: 24 * GIB,
            bandwidth_gbps: None,
        };
        let mut i = input(&m, GIB, 8192);
        i.is_approximate = true;
        assert!(estimate(&i, &env).unwrap().is_approximate);
    }

    fn v(q: &str, gb: u64) -> VariantInput {
        VariantInput {
            quant: Quant::new(q),
            weights_bytes: gb * GIB,
        }
    }

    #[test]
    fn best_variant_prefers_highest_good() {
        let m = meta();
        let env = EstimateEnv {
            budget_bytes: 24 * GIB,
            bandwidth_gbps: None,
        };
        let variants = [v("Q3_K_S", 3), v("Q8_0", 8), v("Q4_K_M", 5), v("Q6_K", 6)];
        let (i, e) = best_variant(&m, &variants, 8192, KvCacheType::F16, &env)
            .unwrap()
            .unwrap();
        // Q8_0: 8 + 1 (kv) + 1.4 overhead = 10.4 GiB <= 70 % of 24 GiB.
        assert_eq!(variants[i].quant.as_str(), "Q8_0");
        assert_eq!(e.rating, Rating::Good);
    }

    #[test]
    fn best_variant_falls_back_to_fair_and_skips_unrecommendable() {
        let m = meta();
        let env = EstimateEnv {
            budget_bytes: 10 * GIB,
            bandwidth_gbps: None,
        };
        // Q8_0 does not fit, Q6_K is Fair (6+1+1.3=8.3 > 7), Q4_K_M is Good (4+1+1.2 = 6.2),
        // Q2_K would be Good but is never recommended.
        let variants = [v("Q2_K", 1), v("Q8_0", 8), v("Q6_K", 6), v("Q4_K_M", 4)];
        let (i, _) = best_variant(&m, &variants, 8192, KvCacheType::F16, &env)
            .unwrap()
            .unwrap();
        assert_eq!(
            variants[i].quant.as_str(),
            "Q4_K_M",
            "Good wins over a higher Fair"
        );

        let env = EstimateEnv {
            budget_bytes: 17 * GIB / 2,
            bandwidth_gbps: None,
        };
        let variants = [v("Q6_K", 6), v("Q5_K_M", 5)];
        let (i, e) = best_variant(&m, &variants, 8192, KvCacheType::F16, &env)
            .unwrap()
            .unwrap();
        // Q6_K needs 8.3 GiB of 8.5 (Poor); Q5_K_M needs 7.25 GiB (Fair).
        assert_eq!(e.rating, Rating::Fair);
        assert_eq!(variants[i].quant.as_str(), "Q5_K_M");
    }

    #[test]
    fn best_variant_none_when_nothing_qualifies() {
        let m = meta();
        let env = EstimateEnv {
            budget_bytes: 2 * GIB,
            bandwidth_gbps: None,
        };
        assert!(best_variant(
            &m,
            &[v("Q8_0", 8), v("Q2_K", 1)],
            8192,
            KvCacheType::F16,
            &env
        )
        .unwrap()
        .is_none());
        assert!(best_variant(&m, &[], 8192, KvCacheType::F16, &env)
            .unwrap()
            .is_none());
    }
}
