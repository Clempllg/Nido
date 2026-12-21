//! Nominal desktop GPU memory bandwidth. Sources are listed in docs/gpu-bandwidth.md.

// Exact model names prevent a laptop, Ti, SUPER, or other variant from matching its base model.
// Entries are (normalized model, nominal GB/s).
const GPUS: &[(&str, f64)] = &[
    ("geforce rtx 5090", 1792.0),
    ("geforce rtx 5080", 960.0),
    ("geforce rtx 4090", 1008.0),
    ("geforce rtx 3090", 936.0),
    ("geforce rtx 3090 ti", 1008.0),
    ("geforce rtx 4070 ti super", 672.0),
    ("radeon rx 9070 xt", 640.0),
    ("radeon rx 7900 xtx", 960.0),
    ("radeon rx 7900 xt", 800.0),
    ("radeon rx 7800 xt", 624.0),
    ("arc b580", 456.0),
    ("arc a750", 512.0),
    ("arc a580", 512.0),
];

/// Looks up a desktop GPU's nominal memory bandwidth in decimal GB/s.
pub fn gpu_memory_bandwidth_gbps(name: &str) -> Option<f64> {
    let normalized = name.to_ascii_lowercase();
    let normalized = normalized.split_whitespace().collect::<Vec<_>>().join(" ");
    let name = normalized.trim();
    let name = ["nvidia ", "amd ", "intel "]
        .iter()
        .find_map(|prefix| name.strip_prefix(prefix))
        .unwrap_or(name);
    let name = name.strip_suffix(" graphics").unwrap_or(name);
    GPUS.iter()
        .find_map(|(model, bandwidth)| (*model == name).then_some(*bandwidth))
}

/// Computes peak bandwidth from a bus width in bits and effective memory data rate in MT/s.
/// The effective data rate must already account for DDR or other transfers per clock cycle.
pub fn bandwidth_from_transfer_rate(bus_width_bits: u32, rate_mt_s: u32) -> Option<f64> {
    if bus_width_bits == 0 || rate_mt_s == 0 || bus_width_bits % 8 != 0 {
        return None;
    }
    Some(f64::from(bus_width_bits) * f64::from(rate_mt_s) / 8000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_supported_desktop_models_only() {
        assert_eq!(
            gpu_memory_bandwidth_gbps(" NVIDIA   GeForce RTX 4090 "),
            Some(1008.0)
        );
        assert_eq!(
            gpu_memory_bandwidth_gbps("AMD Radeon RX 7900 XT"),
            Some(800.0)
        );
        assert_eq!(
            gpu_memory_bandwidth_gbps("Intel Arc A750 Graphics"),
            Some(512.0)
        );
        assert_eq!(
            gpu_memory_bandwidth_gbps("NVIDIA GeForce RTX 4090 Laptop GPU"),
            None
        );
        assert_eq!(
            gpu_memory_bandwidth_gbps("GeForce RTX 3090 Ti"),
            Some(1008.0)
        );
        assert_eq!(
            gpu_memory_bandwidth_gbps("NVIDIA GeForce RTX 4070 Ti SUPER"),
            Some(672.0)
        );
        assert_eq!(gpu_memory_bandwidth_gbps("GeForce RTX 4090 SUPER"), None);
        assert_eq!(
            gpu_memory_bandwidth_gbps("Intel Arc B580 Graphics"),
            Some(456.0)
        );
        assert_eq!(gpu_memory_bandwidth_gbps("Intel Arc Graphics"), None);
        assert_eq!(gpu_memory_bandwidth_gbps("unknown"), None);
    }

    #[test]
    fn calculates_effective_rate_without_guessing() {
        assert_eq!(bandwidth_from_transfer_rate(384, 21000), Some(1008.0));
        assert_eq!(bandwidth_from_transfer_rate(128, 5600), Some(89.6));
        assert_eq!(bandwidth_from_transfer_rate(0, 5600), None);
        assert_eq!(bandwidth_from_transfer_rate(64, 0), None);
        assert_eq!(bandwidth_from_transfer_rate(63, 5600), None);
    }
}
