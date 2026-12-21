//! Generation and load options (SPEC §4.7).
//!
//! Resolution order (later wins): built-in defaults, global default preset (Settings),
//! per-model defaults (`model_defaults`), per-chat override (`chats.options_override`).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::settings::{DefaultPreset, EngineSettings, FlashAttentionSetting, ThreadsSetting};

/// Largest accepted top-k (the Options panel stops at 200).
const MAX_TOP_K: u32 = 1000;

/// Context length bounds (same as the Engine settings).
const MIN_CONTEXT: u32 = 512;
const MAX_CONTEXT: u32 = 1_048_576;

/// Sampling presets. `Custom` means "values edited by hand".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum Preset {
    /// Low temperature, focused answers.
    Precise,
    /// Default.
    #[default]
    Balanced,
    /// High temperature, varied answers.
    Creative,
    /// Hand-edited values.
    Custom,
}

impl From<DefaultPreset> for Preset {
    fn from(p: DefaultPreset) -> Self {
        match p {
            DefaultPreset::Precise => Preset::Precise,
            DefaultPreset::Balanced => Preset::Balanced,
            DefaultPreset::Creative => Preset::Creative,
        }
    }
}

/// Options sent with every generation request. They apply instantly.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, rename_all = "camelCase")]
pub struct GenerationOptions {
    /// System prompt.
    pub system_prompt: Option<String>,
    /// Sampling temperature.
    pub temperature: f32,
    /// Nucleus sampling.
    pub top_p: f32,
    /// Top-k sampling.
    pub top_k: u32,
    /// Min-p sampling.
    pub min_p: f32,
    /// Repetition penalty.
    pub repeat_penalty: f32,
    /// Random seed (`None` = random).
    #[ts(type = "number | null")]
    pub seed: Option<i64>,
    /// Maximum response length in tokens (`None` = unlimited).
    pub max_tokens: Option<u32>,
    /// Thinking toggle for models that support it.
    pub thinking: Option<bool>,
}

impl Default for GenerationOptions {
    fn default() -> Self {
        Self::for_preset(Preset::Balanced)
    }
}

impl GenerationOptions {
    /// Sampling values of a preset (`Custom` yields Balanced); other fields are unset.
    pub fn for_preset(preset: Preset) -> Self {
        let (temperature, top_p, top_k, min_p, repeat_penalty) = match preset {
            Preset::Precise => (0.2, 0.90, 40, 0.05, 1.05),
            Preset::Balanced | Preset::Custom => (0.7, 0.95, 40, 0.05, 1.10),
            Preset::Creative => (1.0, 0.98, 100, 0.02, 1.10),
        };
        Self {
            system_prompt: None,
            temperature,
            top_p,
            top_k,
            min_p,
            repeat_penalty,
            seed: None,
            max_tokens: None,
            thinking: None,
        }
    }

    /// The preset whose sampling values equal these ones, or `Custom`.
    pub fn detect_preset(&self) -> Preset {
        [Preset::Precise, Preset::Balanced, Preset::Creative]
            .into_iter()
            .find(|p| {
                let o = Self::for_preset(*p);
                o.temperature == self.temperature
                    && o.top_p == self.top_p
                    && o.top_k == self.top_k
                    && o.min_p == self.min_p
                    && o.repeat_penalty == self.repeat_penalty
            })
            .unwrap_or(Preset::Custom)
    }
}

/// A partial update of [`GenerationOptions`]. Absent fields are left untouched.
///
/// Setting a preset replaces the five sampling values; editing any sampling value without a
/// preset switches to the preset that matches, or `Custom`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, rename_all = "camelCase", optional_fields)]
pub struct OptionsPatch {
    /// Preset to apply.
    pub preset: Option<Preset>,
    /// System prompt (empty string clears it).
    pub system_prompt: Option<String>,
    /// Sampling temperature.
    pub temperature: Option<f32>,
    /// Nucleus sampling.
    pub top_p: Option<f32>,
    /// Top-k sampling.
    pub top_k: Option<u32>,
    /// Min-p sampling.
    pub min_p: Option<f32>,
    /// Repetition penalty.
    pub repeat_penalty: Option<f32>,
    /// Random seed; a negative value clears it (random seed, overriding an inherited one).
    #[ts(type = "number", optional)]
    pub seed: Option<i64>,
    /// Maximum response length (0 = unlimited).
    pub max_tokens: Option<u32>,
    /// Thinking toggle.
    pub thinking: Option<bool>,
}

impl OptionsPatch {
    fn touches_sampling(&self) -> bool {
        self.temperature.is_some()
            || self.top_p.is_some()
            || self.top_k.is_some()
            || self.min_p.is_some()
            || self.repeat_penalty.is_some()
    }

    /// Applies the patch to `base` and returns the new preset.
    pub fn apply(&self, base: &mut GenerationOptions, current: Preset) -> Preset {
        if let Some(preset) = self.preset.filter(|p| *p != Preset::Custom) {
            let p = GenerationOptions::for_preset(preset);
            base.temperature = p.temperature;
            base.top_p = p.top_p;
            base.top_k = p.top_k;
            base.min_p = p.min_p;
            base.repeat_penalty = p.repeat_penalty;
        }
        // Values come from the UI and from stored JSON: keep them in the ranges llama.cpp
        // accepts (the Options panel uses the same bounds). Non-finite numbers are ignored.
        let finite =
            |v: Option<f32>, lo: f32, hi: f32| v.filter(|v| v.is_finite()).map(|v| v.clamp(lo, hi));
        if let Some(v) = finite(self.temperature, 0.0, 2.0) {
            base.temperature = v;
        }
        if let Some(v) = finite(self.top_p, 0.0, 1.0) {
            base.top_p = v;
        }
        if let Some(v) = self.top_k {
            base.top_k = v.min(MAX_TOP_K);
        }
        if let Some(v) = finite(self.min_p, 0.0, 1.0) {
            base.min_p = v;
        }
        if let Some(v) = finite(self.repeat_penalty, 0.5, 2.0) {
            base.repeat_penalty = v;
        }
        if let Some(v) = &self.system_prompt {
            base.system_prompt = (!v.trim().is_empty()).then(|| v.clone());
        }
        if let Some(v) = self.seed {
            // A negative seed means "random" and clears an inherited one.
            base.seed = (v >= 0).then_some(v);
        }
        if let Some(v) = self.max_tokens {
            base.max_tokens = (v > 0).then_some(v);
        }
        if self.thinking.is_some() {
            base.thinking = self.thinking;
        }
        match self.preset {
            Some(Preset::Custom) => Preset::Custom,
            _ if self.touches_sampling() => base.detect_preset(),
            Some(p) => p,
            None => current,
        }
    }

    /// Merges `newer` on top of `self` (used to accumulate a chat override).
    pub fn merged_with(&self, newer: &OptionsPatch) -> OptionsPatch {
        // A new preset invalidates earlier sampling edits.
        let reset = newer.preset.is_some_and(|p| p != Preset::Custom);
        let keep = |old: Option<f32>, new: Option<f32>| if reset { new } else { new.or(old) };
        OptionsPatch {
            preset: newer.preset.or(self.preset),
            system_prompt: newer.system_prompt.clone().or(self.system_prompt.clone()),
            temperature: keep(self.temperature, newer.temperature),
            top_p: keep(self.top_p, newer.top_p),
            top_k: if reset {
                newer.top_k
            } else {
                newer.top_k.or(self.top_k)
            },
            min_p: keep(self.min_p, newer.min_p),
            repeat_penalty: keep(self.repeat_penalty, newer.repeat_penalty),
            seed: newer.seed.or(self.seed),
            max_tokens: newer.max_tokens.or(self.max_tokens),
            thinking: newer.thinking.or(self.thinking),
        }
    }
}

/// Generation options together with the preset they correspond to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ResolvedOptions {
    /// Active preset.
    pub preset: Preset,
    /// Effective values.
    pub options: GenerationOptions,
}

impl ResolvedOptions {
    /// Built-in defaults for the global default preset.
    pub fn from_default_preset(preset: DefaultPreset) -> Self {
        let preset = Preset::from(preset);
        Self {
            preset,
            options: GenerationOptions::for_preset(preset),
        }
    }

    /// Applies a patch on top of these options.
    pub fn apply(&mut self, patch: &OptionsPatch) {
        self.preset = patch.apply(&mut self.options, self.preset);
    }
}

/// Per-model defaults stored in `model_defaults.options` (SPEC §7).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, rename_all = "camelCase")]
pub struct ModelDefaults {
    /// Patch applied on top of the global default preset.
    pub generation: OptionsPatch,
    /// Load options used when this model is loaded (addition to the SPEC: the table only
    /// mentions generation options, but the context length is a per-model choice).
    pub load: Option<LoadOptions>,
}

/// GPU offload: automatic, all layers, or an explicit count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, TS)]
#[ts(export, type = "\"auto\" | \"all\" | number")]
pub enum GpuLayers {
    /// Estimate offload automatically.
    #[default]
    Auto,
    /// Offload everything.
    All,
    /// Offload this many layers.
    Count(u32),
}

impl std::fmt::Display for GpuLayers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Auto => f.write_str("auto"),
            Self::All => f.write_str("all"),
            Self::Count(layers) => layers.fmt(f),
        }
    }
}

/// Flash attention mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum FlashAttention {
    /// Let llama.cpp decide.
    #[default]
    Auto,
    /// Force on.
    On,
    /// Force off.
    Off,
}

impl FlashAttention {
    /// Value of the `-fa` flag.
    pub fn as_flag(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::On => "on",
            Self::Off => "off",
        }
    }
}

impl Serialize for GpuLayers {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Auto => s.serialize_str("auto"),
            Self::All => s.serialize_str("all"),
            Self::Count(n) => s.serialize_u32(*n),
        }
    }
}

impl<'de> Deserialize<'de> for GpuLayers {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Name(String),
            Count(u32),
        }
        match Raw::deserialize(d)? {
            Raw::Name(n) if n == "auto" => Ok(Self::Auto),
            Raw::Name(n) if n == "all" => Ok(Self::All),
            Raw::Name(n) => Err(serde::de::Error::custom(format!(
                "expected \"auto\", \"all\" or a number, got \"{n}\""
            ))),
            Raw::Count(n) => Ok(Self::Count(n)),
        }
    }
}

/// Options that need a model reload (SPEC §4.7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, rename_all = "camelCase")]
pub struct LoadOptions {
    /// Context length in tokens.
    pub context_length: u32,
    /// GPU offload.
    pub gpu_layers: GpuLayers,
    /// Flash attention.
    pub flash_attention: FlashAttention,
    /// Threads (`None` = performance cores).
    pub threads: Option<u32>,
    /// Logical batch size.
    pub batch_size: Option<u32>,
}

impl Default for LoadOptions {
    fn default() -> Self {
        Self {
            context_length: 8192,
            gpu_layers: GpuLayers::Auto,
            flash_attention: FlashAttention::Auto,
            threads: None,
            batch_size: None,
        }
    }
}

impl LoadOptions {
    /// Load options derived from the Settings > Engine section.
    pub fn from_engine(engine: &EngineSettings) -> Self {
        Self {
            context_length: engine.context_length,
            gpu_layers: engine.gpu_layers.into(),
            flash_attention: match engine.flash_attention {
                FlashAttentionSetting::Auto => FlashAttention::Auto,
                FlashAttentionSetting::On => FlashAttention::On,
                FlashAttentionSetting::Off => FlashAttention::Off,
            },
            threads: match engine.threads {
                ThreadsSetting::Auto => None,
                ThreadsSetting::Count(n) => Some(n),
            },
            batch_size: engine.batch_size,
        }
    }

    /// Command-line flags for `llama-server` (verified against `--help`, see
    /// `scripts/build-llama-server.sh`). `performance_cores` is used when `threads` is `None`.
    pub fn to_args(&self, performance_cores: Option<u32>) -> Vec<String> {
        let mut args = vec![
            "-c".to_string(),
            self.context_length
                .clamp(MIN_CONTEXT, MAX_CONTEXT)
                .to_string(),
            "-ngl".to_string(),
            self.gpu_layers.to_string(),
            "-fa".to_string(),
            self.flash_attention.as_flag().to_string(),
        ];
        if let Some(t) = self.threads.or(performance_cores).filter(|t| *t > 0) {
            args.push("-t".into());
            args.push(t.to_string());
        }
        if let Some(b) = self.batch_size.filter(|b| *b > 0) {
            args.push("-b".into());
            args.push(b.to_string());
        }
        args
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_table_matches_spec() {
        let p = GenerationOptions::for_preset(Preset::Precise);
        assert_eq!((p.temperature, p.top_p, p.top_k), (0.2, 0.90, 40));
        assert_eq!((p.min_p, p.repeat_penalty), (0.05, 1.05));
        let c = GenerationOptions::for_preset(Preset::Creative);
        assert_eq!((c.temperature, c.top_p, c.top_k), (1.0, 0.98, 100));
        assert_eq!((c.min_p, c.repeat_penalty), (0.02, 1.10));
        assert_eq!(
            GenerationOptions::default().detect_preset(),
            Preset::Balanced
        );
    }

    #[test]
    fn editing_a_value_switches_to_custom_and_back() {
        let mut r = ResolvedOptions::from_default_preset(DefaultPreset::Balanced);
        r.apply(&OptionsPatch {
            temperature: Some(0.5),
            ..Default::default()
        });
        assert_eq!(r.preset, Preset::Custom);
        r.apply(&OptionsPatch {
            temperature: Some(0.2),
            top_p: Some(0.9),
            repeat_penalty: Some(1.05),
            ..Default::default()
        });
        assert_eq!(r.preset, Preset::Precise);
        r.apply(&OptionsPatch {
            preset: Some(Preset::Creative),
            ..Default::default()
        });
        assert_eq!(r.options.top_k, 100);
        assert_eq!(r.preset, Preset::Creative);
    }

    #[test]
    fn non_sampling_edits_keep_the_preset() {
        let mut r = ResolvedOptions::from_default_preset(DefaultPreset::Creative);
        r.apply(&OptionsPatch {
            system_prompt: Some("Be brief".into()),
            max_tokens: Some(256),
            seed: Some(7),
            ..Default::default()
        });
        assert_eq!(r.preset, Preset::Creative);
        assert_eq!(r.options.system_prompt.as_deref(), Some("Be brief"));
        assert_eq!(r.options.max_tokens, Some(256));
        r.apply(&OptionsPatch {
            system_prompt: Some("  ".into()),
            max_tokens: Some(0),
            ..Default::default()
        });
        assert_eq!(r.options.system_prompt, None);
        assert_eq!(r.options.max_tokens, None);
    }

    #[test]
    fn merging_overrides_drops_stale_sampling_edits_on_new_preset() {
        let first = OptionsPatch {
            temperature: Some(0.5),
            system_prompt: Some("x".into()),
            ..Default::default()
        };
        let second = OptionsPatch {
            preset: Some(Preset::Precise),
            ..Default::default()
        };
        let merged = first.merged_with(&second);
        assert_eq!(merged.temperature, None);
        assert_eq!(merged.system_prompt.as_deref(), Some("x"));
        assert_eq!(merged.preset, Some(Preset::Precise));
    }

    #[test]
    fn load_options_map_to_server_flags() {
        let args = LoadOptions::default().to_args(Some(6));
        assert_eq!(args.join(" "), "-c 8192 -ngl auto -fa auto -t 6");
        assert_eq!(
            LoadOptions {
                gpu_layers: GpuLayers::All,
                ..Default::default()
            }
            .to_args(None)[3],
            "all"
        );
        let custom = LoadOptions {
            context_length: 4096,
            gpu_layers: GpuLayers::Count(12),
            flash_attention: FlashAttention::Off,
            threads: Some(2),
            batch_size: Some(512),
        };
        assert_eq!(
            custom.to_args(Some(6)).join(" "),
            "-c 4096 -ngl 12 -fa off -t 2 -b 512"
        );
    }

    #[test]
    fn out_of_range_values_are_clamped_and_non_finite_ignored() {
        let mut o = GenerationOptions::default();
        OptionsPatch {
            temperature: Some(50.0),
            top_p: Some(-1.0),
            top_k: Some(u32::MAX),
            min_p: Some(f32::NAN),
            repeat_penalty: Some(f32::INFINITY),
            ..Default::default()
        }
        .apply(&mut o, Preset::Balanced);
        assert_eq!((o.temperature, o.top_p, o.top_k), (2.0, 0.0, 1000));
        assert_eq!((o.min_p, o.repeat_penalty), (0.05, 1.10));
        let huge = LoadOptions {
            context_length: 0,
            ..LoadOptions::default()
        };
        assert_eq!(huge.to_args(None)[1], "512");
    }

    #[test]
    fn gpu_layers_serde() {
        assert_eq!(
            serde_json::to_string(&GpuLayers::Auto).unwrap(),
            r#""auto""#
        );
        assert_eq!(
            serde_json::from_str::<GpuLayers>(r#""auto""#).unwrap(),
            GpuLayers::Auto
        );
        assert_eq!(serde_json::to_string(&GpuLayers::All).unwrap(), "\"all\"");
        assert_eq!(
            serde_json::from_str::<GpuLayers>("7").unwrap(),
            GpuLayers::Count(7)
        );
        assert!(serde_json::from_str::<GpuLayers>("\"x\"").is_err());
    }
}
