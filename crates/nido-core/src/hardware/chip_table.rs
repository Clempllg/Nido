//! Apple Silicon chip parsing and memory bandwidth lookup.
//!
//! Every bandwidth value is documented with its source in `docs/chip-table.md`.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Tier of an Apple Silicon chip within its generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum ChipTier {
    /// Base chip (e.g. M3).
    Base,
    /// Pro chip (e.g. M3 Pro).
    Pro,
    /// Max chip (e.g. M3 Max).
    Max,
    /// Ultra chip (e.g. M3 Ultra).
    Ultra,
}

/// A parsed Apple Silicon chip, e.g. generation 3 + [`ChipTier::Pro`] for "Apple M3 Pro".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AppleChip {
    /// Generation number (the `3` in "M3").
    pub generation: u8,
    /// Tier within the generation.
    pub tier: ChipTier,
}

/// Parses a brand string such as `"Apple M3 Pro"`. Returns `None` for anything that is not a
/// recognised `Apple M<n> [Pro|Max|Ultra]` string.
pub fn parse_chip_name(brand: &str) -> Option<AppleChip> {
    let rest = brand.trim().strip_prefix("Apple M")?;
    let digits_end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    if digits_end == 0 {
        return None;
    }
    let generation: u8 = rest[..digits_end].parse().ok()?;
    let tier = match rest[digits_end..].trim() {
        "" => ChipTier::Base,
        "Pro" => ChipTier::Pro,
        "Max" => ChipTier::Max,
        "Ultra" => ChipTier::Ultra,
        _ => return None,
    };
    Some(AppleChip { generation, tier })
}

/// Returns the unified memory bandwidth in GB/s for a chip, or `None` when unknown.
///
/// Some Max chips are sold in two GPU-core bins with different bandwidth; for those, an
/// unknown GPU core count yields `None` rather than a guess.
pub fn memory_bandwidth_gbps(chip: AppleChip, gpu_cores: Option<u32>) -> Option<f64> {
    use ChipTier::{Base, Max, Pro, Ultra};
    let binned = |low_max_cores: u32, low: f64, high: f64| {
        gpu_cores.map(|c| if c <= low_max_cores { low } else { high })
    };
    match (chip.generation, chip.tier) {
        (1, Base) => Some(68.0),
        (1, Pro) => Some(200.0),
        (1, Max) => Some(400.0),
        (1, Ultra) => Some(800.0),
        (2, Base) => Some(100.0),
        (2, Pro) => Some(200.0),
        (2, Max) => Some(400.0),
        (2, Ultra) => Some(800.0),
        (3, Base) => Some(100.0),
        (3, Pro) => Some(150.0),
        (3, Max) => binned(30, 300.0, 400.0),
        (3, Ultra) => Some(819.0),
        (4, Base) => Some(120.0),
        (4, Pro) => Some(273.0),
        (4, Max) => binned(32, 410.0, 546.0),
        (5, Base) => Some(153.0),
        (5, Pro) => Some(307.0),
        // Only the full 40-core GPU bin (614 GB/s) is documented by Apple; the lower bin is
        // left unknown rather than guessed.
        (5, Max) => gpu_cores.filter(|c| *c >= 40).map(|_| 614.0),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chip(generation: u8, tier: ChipTier) -> AppleChip {
        AppleChip { generation, tier }
    }

    #[test]
    fn parses_all_tiers() {
        assert_eq!(parse_chip_name("Apple M1"), Some(chip(1, ChipTier::Base)));
        assert_eq!(
            parse_chip_name("Apple M3 Pro"),
            Some(chip(3, ChipTier::Pro))
        );
        assert_eq!(
            parse_chip_name("Apple M4 Max"),
            Some(chip(4, ChipTier::Max))
        );
        assert_eq!(
            parse_chip_name("Apple M2 Ultra"),
            Some(chip(2, ChipTier::Ultra))
        );
        assert_eq!(
            parse_chip_name("  Apple M5 Pro "),
            Some(chip(5, ChipTier::Pro))
        );
        assert_eq!(parse_chip_name("Apple M12"), Some(chip(12, ChipTier::Base)));
    }

    #[test]
    fn rejects_unknown_names() {
        assert_eq!(parse_chip_name("Intel(R) Core(TM) i9"), None);
        assert_eq!(parse_chip_name("Apple M"), None);
        assert_eq!(parse_chip_name("Apple M3 Turbo"), None);
        assert_eq!(parse_chip_name("Apple A18"), None);
        assert_eq!(parse_chip_name(""), None);
    }

    #[test]
    fn unbinned_lookups() {
        assert_eq!(
            memory_bandwidth_gbps(chip(1, ChipTier::Base), None),
            Some(68.0)
        );
        assert_eq!(
            memory_bandwidth_gbps(chip(3, ChipTier::Pro), Some(18)),
            Some(150.0)
        );
        assert_eq!(
            memory_bandwidth_gbps(chip(4, ChipTier::Pro), None),
            Some(273.0)
        );
        assert_eq!(
            memory_bandwidth_gbps(chip(5, ChipTier::Base), None),
            Some(153.0)
        );
        assert_eq!(
            memory_bandwidth_gbps(chip(5, ChipTier::Pro), Some(20)),
            Some(307.0)
        );
        assert_eq!(
            memory_bandwidth_gbps(chip(3, ChipTier::Ultra), None),
            Some(819.0)
        );
        assert_eq!(
            memory_bandwidth_gbps(chip(2, ChipTier::Ultra), None),
            Some(800.0)
        );
    }

    #[test]
    fn binned_chips() {
        let m3max = chip(3, ChipTier::Max);
        assert_eq!(memory_bandwidth_gbps(m3max, Some(30)), Some(300.0));
        assert_eq!(memory_bandwidth_gbps(m3max, Some(40)), Some(400.0));
        assert_eq!(memory_bandwidth_gbps(m3max, None), None);
        let m4max = chip(4, ChipTier::Max);
        assert_eq!(memory_bandwidth_gbps(m4max, Some(32)), Some(410.0));
        assert_eq!(memory_bandwidth_gbps(m4max, Some(40)), Some(546.0));
        let m5max = chip(5, ChipTier::Max);
        assert_eq!(memory_bandwidth_gbps(m5max, Some(40)), Some(614.0));
        assert_eq!(memory_bandwidth_gbps(m5max, Some(32)), None);
    }

    #[test]
    fn unknown_generation_is_none() {
        assert_eq!(memory_bandwidth_gbps(chip(9, ChipTier::Base), None), None);
    }
}
