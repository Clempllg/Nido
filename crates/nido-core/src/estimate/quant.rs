//! Quantization parsing and quality ranking.

use std::fmt;
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A quantization name, normalised to upper case (e.g. `Q4_K_M`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Quant(String);

impl Quant {
    /// Creates a quant from a name, normalising case.
    pub fn new(name: &str) -> Self {
        Self(name.trim().to_ascii_uppercase())
    }

    /// Parses the quantization out of a file name, e.g. `qwen-q4_k_m.gguf` -> `Q4_K_M`.
    ///
    /// The pattern is the one from SPEC §4.3 with three deliberate adjustments: boundaries are
    /// "not alphanumeric" instead of `\b` (so `_Q4_K_M` after an underscore matches), and the
    /// Unsloth `_XL` / `_L` suffixes are accepted for K-quants, the `FP16` spelling (used by real repos) maps to `F16`, and `MXFP4` (the native format of gpt-oss, added in M3) is accepted.
    pub fn parse(file_name: &str) -> Option<Self> {
        static RE: OnceLock<Option<Regex>> = OnceLock::new();
        let re = RE
            .get_or_init(|| {
                Regex::new(
                    r"(?i)(?:^|[^A-Za-z0-9])(IQ[1-4]_[A-Z0-9_]+|Q[2-8]_K(?:_(?:XL|[SML]))?|Q[4-8]_[01]|MXFP4|BF16|FP16|F16|F32)(?:[^A-Za-z0-9]|$)",
                )
                .ok()
            })
            .as_ref()?;
        // Search the last path component first: directories may mention other quants.
        let base = file_name.rsplit('/').next().unwrap_or(file_name);
        let caps = re.captures(base)?;
        let name = caps.get(1)?.as_str().trim_end_matches('_');
        Some(if name.eq_ignore_ascii_case("FP16") {
            Self::new("F16")
        } else {
            Self::new(name)
        })
    }

    /// The normalised name.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Quality rank (higher is better), `None` for quants below `Q3_K_S` or not in the
    /// SPEC §4.3 ordering. Variants that are not listed but are equivalent in practice share
    /// the rank of their closest listed sibling (see `RANKS`).
    pub fn quality_rank(&self) -> Option<u8> {
        RANKS
            .iter()
            .find(|(name, _)| *name == self.0)
            .map(|(_, rank)| *rank)
    }

    /// Whether Nido may *recommend* this quant (never below `Q3_K_S`).
    pub fn is_recommendable(&self) -> bool {
        self.quality_rank().is_some()
    }
}

impl fmt::Display for Quant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// SPEC order: `F16/BF16 > Q8_0 > Q6_K > Q5_K_M > Q5_K_S > Q4_K_M > Q4_K_S > IQ4_XS > Q3_K_M >
/// IQ3_M > Q3_K_S`. Additions (not in the spec, flagged in the M1 report): `F32` above `F16`;
/// `Q5_0/Q5_1` = `Q5_K_S`; `Q4_0/Q4_1` = `Q4_K_S`; `Q4_K_L/XL` = `Q4_K_M`; `Q5_K_L/XL` =
/// `Q5_K_M`; `Q6_K_L/XL` = `Q6_K`; `IQ4_NL` = `IQ4_XS`; `Q3_K_L` = `Q3_K_M`.
const RANKS: &[(&str, u8)] = &[
    ("F32", 12),
    ("F16", 11),
    ("BF16", 11),
    ("Q8_0", 10),
    ("Q6_K", 9),
    ("Q6_K_L", 9),
    ("Q6_K_XL", 9),
    ("Q5_K_M", 8),
    ("Q5_K_L", 8),
    ("Q5_K_XL", 8),
    ("Q5_K_S", 7),
    ("Q5_0", 7),
    ("Q5_1", 7),
    ("Q4_K_M", 6),
    ("MXFP4", 6),
    ("Q4_K_L", 6),
    ("Q4_K_XL", 6),
    ("Q4_K_S", 5),
    ("Q4_0", 5),
    ("Q4_1", 5),
    ("IQ4_XS", 4),
    ("IQ4_NL", 4),
    ("Q3_K_M", 3),
    ("Q3_K_L", 3),
    ("IQ3_M", 2),
    ("Q3_K_S", 1),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn p(name: &str) -> Option<String> {
        Quant::parse(name).map(|q| q.to_string())
    }

    #[test]
    fn parses_real_file_names() {
        assert_eq!(
            p("qwen2.5-0.5b-instruct-q4_k_m.gguf").as_deref(),
            Some("Q4_K_M")
        );
        assert_eq!(
            p("Meta-Llama-3.1-8B-Instruct-Q6_K.gguf").as_deref(),
            Some("Q6_K")
        );
        assert_eq!(
            p("Meta-Llama-3.1-8B-Instruct.Q8_0.gguf").as_deref(),
            Some("Q8_0")
        );
        assert_eq!(p("qwen2.5-0.5b-instruct-fp16.gguf").as_deref(), Some("F16"));
        assert_eq!(p("model-F16.gguf").as_deref(), Some("F16"));
        assert_eq!(p("model-BF16.gguf").as_deref(), Some("BF16"));
        assert_eq!(p("model-f32.gguf").as_deref(), Some("F32"));
        assert_eq!(
            p("Llama-3.2-1B-Instruct-IQ4_XS.gguf").as_deref(),
            Some("IQ4_XS")
        );
        assert_eq!(p("x-IQ3_XXS.gguf").as_deref(), Some("IQ3_XXS"));
        assert_eq!(p("x-Q5_K_S.gguf").as_deref(), Some("Q5_K_S"));
        assert_eq!(p("gpt-oss-20b-MXFP4.gguf").as_deref(), Some("MXFP4"));
        assert_eq!(p("x-Q4_0.gguf").as_deref(), Some("Q4_0"));
        assert_eq!(p("x-Q4_1.gguf").as_deref(), Some("Q4_1"));
        assert_eq!(p("x-Q2_K.gguf").as_deref(), Some("Q2_K"));
        assert_eq!(p("x_Q4_K_M.gguf").as_deref(), Some("Q4_K_M"));
        assert_eq!(
            p("gemma-3-12b-it-UD-Q4_K_XL.gguf").as_deref(),
            Some("Q4_K_XL")
        );
        assert_eq!(
            p("Q4_K_M/model-Q4_K_M-00001-of-00002.gguf").as_deref(),
            Some("Q4_K_M")
        );
    }

    #[test]
    fn no_quant() {
        assert_eq!(p("README.md"), None);
        assert_eq!(p("mmproj-model.gguf"), None);
        assert_eq!(p("model-Q9_K_M.gguf"), None);
    }

    #[test]
    fn ranking_follows_the_spec_order() {
        let order = [
            "F16", "Q8_0", "Q6_K", "Q5_K_M", "Q5_K_S", "Q4_K_M", "Q4_K_S", "IQ4_XS", "Q3_K_M",
            "IQ3_M", "Q3_K_S",
        ];
        let ranks: Vec<u8> = order
            .iter()
            .map(|n| Quant::new(n).quality_rank().unwrap())
            .collect();
        assert!(ranks.windows(2).all(|w| w[0] > w[1]), "{ranks:?}");
        assert_eq!(
            Quant::new("BF16").quality_rank(),
            Quant::new("F16").quality_rank()
        );
        assert!(Quant::new("F32").quality_rank() > Quant::new("F16").quality_rank());
    }

    #[test]
    fn below_q3_k_s_is_not_recommendable() {
        for n in ["Q2_K", "IQ2_M", "IQ1_S", "IQ3_XXS", "Q2_K_S"] {
            assert!(!Quant::new(n).is_recommendable(), "{n}");
        }
        assert!(Quant::new("q3_k_s").is_recommendable());
    }
}
