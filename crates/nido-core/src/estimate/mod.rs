//! Memory, speed and rating estimates (SPEC §4.3).

mod memory;
mod quant;
mod rating;
mod speed;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::gguf::GgufMetadata;
use crate::hardware::{effective_budget, HardwareProfile, MemorySnapshot, MemoryTopology};

pub use memory::{
    effective_context, kv_cache_bytes, overhead_bytes, KvCacheType, OVERHEAD_BASE_BYTES,
    OVERHEAD_WEIGHTS_DIVISOR,
};
pub use quant::Quant;
pub use rating::{
    rate, Rating, FAIR_MAX_MEMORY_PERCENT, FAIR_MIN_TPS, GOOD_MAX_MEMORY_PERCENT, GOOD_MIN_TPS,
};
pub use speed::{tokens_per_second, CPU_EFFICIENCY, EFFICIENCY};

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
    /// Fraction of `bandwidth_gbps` reached in practice: [`CPU_EFFICIENCY`] when that memory is
    /// read by the CPU, [`EFFICIENCY`] otherwise. The GPU tier always uses [`EFFICIENCY`].
    pub efficiency: f64,
    /// Independent GPU memory and bandwidth, absent for a single memory pool.
    pub discrete: Option<DiscreteMemory>,
}

/// Dedicated GPU tier; `EstimateEnv::budget_bytes` is the usable system RAM budget.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DiscreteMemory {
    /// Dedicated GPU capacity.
    pub budget_bytes: u64,
    /// Dedicated GPU bandwidth in GB/s, if measured.
    pub bandwidth_gbps: Option<f64>,
}

impl EstimateEnv {
    /// Builds an environment from a hardware profile, with separate RAM and VRAM
    /// bandwidths on discrete machines.
    pub fn from_profile(
        profile: &HardwareProfile,
        snapshot: Option<&MemorySnapshot>,
        loaded_bytes: u64,
    ) -> Self {
        match profile.memory_topology {
            MemoryTopology::Discrete {
                ram_bytes,
                vram_bytes,
            } => Self {
                budget_bytes: snapshot
                    // Only the total loaded file size is known. Its RAM share is unknown.
                    .map_or(ram_bytes, |s| effective_budget(ram_bytes, s, 0)),
                bandwidth_gbps: profile.system_memory_bandwidth_gbps,
                efficiency: CPU_EFFICIENCY,
                discrete: Some(DiscreteMemory {
                    budget_bytes: vram_bytes,
                    bandwidth_gbps: profile.memory_bandwidth_gbps,
                }),
            },
            _ => Self {
                budget_bytes: snapshot.map_or(profile.usable_bytes(), |s| {
                    profile.effective_budget(s, loaded_bytes)
                }),
                bandwidth_gbps: profile.memory_bandwidth_gbps,
                // With an integrated GPU, llama-server offloads to it: not a CPU run.
                efficiency: match profile.memory_topology {
                    MemoryTopology::CpuOnly { .. } if profile.gpu_devices.is_empty() => {
                        CPU_EFFICIENCY
                    }
                    _ => EFFICIENCY,
                },
                discrete: None,
            },
        }
    }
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
    /// Number of repeating model blocks estimated to fit in dedicated GPU memory.
    /// A full fit includes the output layer in the weight estimate.
    /// Absent for unified-memory and CPU-only systems.
    pub gpu_layers: Option<u32>,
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
    let (budget, tps, gpu_layers, rating) = if let Some(gpu) = env.discrete {
        let available = gpu.budget_bytes.saturating_sub(overhead);
        let blocks = input.metadata.block_count;
        let layer_bytes = u128::from(input.weights_bytes) + u128::from(kv);
        let layers = if input.weights_bytes == 0 || blocks == 0 {
            0
        } else {
            ((u128::from(available) * u128::from(blocks) / layer_bytes).min(u128::from(blocks)))
                as u32
        };
        let proportion = |bytes: u64| {
            (u128::from(bytes) * u128::from(layers) / u128::from(blocks.max(1))) as u64
        };
        let gpu_weights = proportion(input.weights_bytes);
        let cpu_weights = input.weights_bytes - gpu_weights;
        let tps = speed::split_tokens_per_second(
            gpu_weights,
            gpu.bandwidth_gbps,
            cpu_weights,
            env.bandwidth_gbps,
            env.efficiency,
        );
        let (budget, gpu_used) = if layers == 0 {
            (env.budget_bytes, 0)
        } else {
            (
                env.budget_bytes.saturating_add(gpu.budget_bytes),
                overhead + gpu_weights + proportion(kv),
            )
        };
        let base_rating = if total.saturating_sub(gpu_used) > env.budget_bytes {
            Rating::WontFit
        } else {
            rate(total, budget, tps)
        };
        let rating = if base_rating == Rating::Good && (layers < blocks || blocks == 0) {
            Rating::Fair
        } else {
            base_rating
        };
        (budget, tps, Some(layers), rating)
    } else {
        let tps = tokens_per_second(env.bandwidth_gbps, input.weights_bytes, env.efficiency);
        (
            env.budget_bytes,
            tps,
            None,
            rate(total, env.budget_bytes, tps),
        )
    };
    let memory_ratio = if budget == 0 {
        f32::INFINITY
    } else {
        (total as f64 / budget as f64) as f32
    };
    Ok(Estimate {
        weights_bytes: input.weights_bytes,
        kv_cache_bytes: kv,
        overhead_bytes: overhead,
        total_bytes: total,
        budget_bytes: budget,
        memory_ratio,
        tokens_per_second: tps,
        rating,
        gpu_layers,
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
    use crate::hardware::GpuDevice;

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
    fn discrete_tiers_and_unknown_bandwidth() {
        let m = meta();
        let env = EstimateEnv {
            budget_bytes: 32 * GIB,
            bandwidth_gbps: Some(50.0),
            efficiency: EFFICIENCY,
            discrete: Some(DiscreteMemory {
                budget_bytes: 16 * GIB,
                bandwidth_gbps: Some(400.0),
            }),
        };
        let full = estimate(&input(&m, 8 * GIB, 8192), &env).unwrap();
        assert_eq!(full.gpu_layers, Some(32));
        assert_eq!(full.rating, Rating::Good);
        let partial_env = EstimateEnv {
            discrete: Some(DiscreteMemory {
                budget_bytes: 6 * GIB,
                bandwidth_gbps: Some(400.0),
            }),
            ..env
        };
        let partial = estimate(&input(&m, 8 * GIB, 8192), &partial_env).unwrap();
        let layers = partial.gpu_layers.unwrap();
        assert!(layers > 0 && layers < 32);
        let gpu = 8.0 * GIB as f64 * layers as f64 / 32.0;
        let cpu = 8.0 * GIB as f64 - gpu;
        let expected = EFFICIENCY / (gpu / 400e9 + cpu / 50e9);
        assert!((partial.tokens_per_second.unwrap() as f64 - expected).abs() < 0.001);
        assert_ne!(partial.rating, Rating::Good);
        let unknown = estimate(
            &input(&m, 8 * GIB, 8192),
            &EstimateEnv {
                bandwidth_gbps: None,
                ..partial_env
            },
        )
        .unwrap();
        assert_eq!(unknown.tokens_per_second, None);
        let cpu = estimate(
            &input(&m, 8 * GIB, 8192),
            &EstimateEnv {
                discrete: Some(DiscreteMemory {
                    budget_bytes: 0,
                    bandwidth_gbps: None,
                }),
                ..env
            },
        )
        .unwrap();
        assert_eq!(cpu.gpu_layers, Some(0));
        assert!(cpu.tokens_per_second.is_some());
        let no_fit = estimate(&input(&m, 64 * GIB, 8192), &env).unwrap();
        assert_eq!(no_fit.rating, Rating::WontFit);
    }

    #[test]
    fn cpu_coefficient_only_applies_to_inference_on_the_cpu() {
        let igpu = GpuDevice {
            name: "Integrated".into(),
            total_bytes: 16 * GIB,
            free_bytes: 15 * GIB,
            dedicated: false,
        };
        let cpu_only = MemoryTopology::CpuOnly {
            ram_bytes: 32 * GIB,
        };
        let unified = MemoryTopology::Unified {
            total_bytes: 32 * GIB,
            usable_bytes: 24 * GIB,
        };
        let discrete = MemoryTopology::Discrete {
            ram_bytes: 32 * GIB,
            vram_bytes: 8 * GIB,
        };
        for (topology, gpu_devices, expected) in [
            (cpu_only.clone(), vec![], CPU_EFFICIENCY),
            (cpu_only, vec![igpu.clone()], EFFICIENCY),
            (unified.clone(), vec![], EFFICIENCY),
            (unified, vec![igpu.clone()], EFFICIENCY),
            // The bandwidth of a discrete environment is the system RAM one.
            (discrete, vec![igpu], CPU_EFFICIENCY),
        ] {
            let profile = profile(topology.clone(), gpu_devices);
            let env = EstimateEnv::from_profile(&profile, None, 0);
            assert_eq!(env.efficiency, expected, "{topology:?}");
        }
    }

    #[test]
    fn single_pool_speed_uses_the_environment_coefficient() {
        let m = meta();
        let env = EstimateEnv {
            budget_bytes: 24 * GIB,
            bandwidth_gbps: Some(100.0),
            efficiency: CPU_EFFICIENCY,
            discrete: None,
        };
        let e = estimate(&input(&m, 4_000_000_000, 8192), &env).unwrap();
        let tps = e.tokens_per_second.unwrap();
        assert!((tps - 15.5).abs() < 1e-3, "{tps}"); // 100e9/4e9*0.62
    }

    #[test]
    fn each_tier_uses_its_own_coefficient() {
        let m = meta();
        let weights = 8 * GIB;
        let speed = |vram: u64| {
            let env = EstimateEnv {
                budget_bytes: 32 * GIB,
                bandwidth_gbps: Some(50.0),
                efficiency: CPU_EFFICIENCY,
                discrete: Some(DiscreteMemory {
                    budget_bytes: vram,
                    bandwidth_gbps: Some(400.0),
                }),
            };
            let e = estimate(&input(&m, weights, 8192), &env).unwrap();
            (
                e.gpu_layers.unwrap(),
                f64::from(e.tokens_per_second.unwrap()),
            )
        };

        let (layers, tps) = speed(16 * GIB);
        assert_eq!(layers, 32);
        let expected = 400e9 * 0.65 / weights as f64;
        assert!((tps - expected).abs() < 0.001, "{tps} {expected}");

        let (layers, tps) = speed(0);
        assert_eq!(layers, 0);
        let expected = 50e9 * 0.62 / weights as f64;
        assert!((tps - expected).abs() < 0.001, "{tps} {expected}");

        let (layers, tps) = speed(6 * GIB);
        assert!(layers > 0 && layers < 32);
        let gpu = weights as f64 * f64::from(layers) / 32.0;
        let cpu = weights as f64 - gpu;
        let expected = 1.0 / (gpu / (400e9 * 0.65) + cpu / (50e9 * 0.62));
        assert!((tps - expected).abs() < 0.001, "{tps} {expected}");
    }

    fn profile(topology: MemoryTopology, gpu_devices: Vec<GpuDevice>) -> HardwareProfile {
        HardwareProfile {
            memory_topology: topology,
            machine_name: "Test PC".into(),
            model_identifier: "test-pc".into(),
            chip_name: "Test CPU".into(),
            cpu_performance_cores: 8,
            cpu_efficiency_cores: 0,
            gpu_devices,
            gpu_cores: None,
            memory_bandwidth_gbps: Some(100.0),
            system_memory_bandwidth_gbps: Some(50.0),
            os_name: "Windows".into(),
            os_version: "11".into(),
        }
    }

    #[test]
    fn vram_without_room_for_a_layer_does_not_increase_cpu_budget() {
        let m = meta();
        let weights = 8 * GIB;
        let env = EstimateEnv {
            budget_bytes: 10 * GIB,
            bandwidth_gbps: Some(50.0),
            efficiency: EFFICIENCY,
            discrete: Some(DiscreteMemory {
                budget_bytes: overhead_bytes(weights),
                bandwidth_gbps: Some(400.0),
            }),
        };
        let estimate = estimate(&input(&m, weights, 8192), &env).unwrap();
        assert_eq!(estimate.gpu_layers, Some(0));
        assert_eq!(estimate.budget_bytes, 10 * GIB);
        assert_eq!(estimate.rating, Rating::WontFit);
    }

    #[test]
    fn discrete_best_variant_uses_tiered_ratings() {
        let m = meta();
        let env = EstimateEnv {
            budget_bytes: 32 * GIB,
            bandwidth_gbps: None,
            efficiency: EFFICIENCY,
            discrete: Some(DiscreteMemory {
                budget_bytes: 8 * GIB,
                bandwidth_gbps: Some(400.0),
            }),
        };
        let variants = [v("Q8_0", 8), v("Q4_K_M", 4)];
        let (index, result) = best_variant(&m, &variants, 8192, KvCacheType::F16, &env)
            .unwrap()
            .unwrap();
        assert_eq!(index, 1);
        assert_eq!(result.rating, Rating::Good);
    }

    #[test]
    fn breakdown_adds_up() {
        let m = meta();
        let env = EstimateEnv {
            budget_bytes: 24 * GIB,
            bandwidth_gbps: Some(150.0),
            efficiency: EFFICIENCY,
            discrete: None,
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
            efficiency: EFFICIENCY,
            discrete: None,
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
            efficiency: EFFICIENCY,
            discrete: None,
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
            efficiency: EFFICIENCY,
            discrete: None,
        };
        assert_eq!(
            estimate(&input(&m, 8 * GIB, 8192), &env).unwrap().rating,
            Rating::WontFit
        );
        let zero = EstimateEnv {
            budget_bytes: 0,
            bandwidth_gbps: None,
            efficiency: EFFICIENCY,
            discrete: None,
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
            efficiency: EFFICIENCY,
            discrete: None,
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
            efficiency: EFFICIENCY,
            discrete: None,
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
            efficiency: EFFICIENCY,
            discrete: None,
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
            efficiency: EFFICIENCY,
            discrete: None,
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
            efficiency: EFFICIENCY,
            discrete: None,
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
