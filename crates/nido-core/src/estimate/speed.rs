//! Decode speed estimate.

/// Fraction of the theoretical memory bandwidth reached in practice (calibrate later).
pub const EFFICIENCY: f64 = 0.65;

/// `tokens_per_second = bandwidth_gbps x 1e9 / weights_bytes x EFFICIENCY`.
///
/// `None` when the bandwidth is unknown or the weights are empty.
pub fn tokens_per_second(bandwidth_gbps: Option<f64>, weights_bytes: u64) -> Option<f32> {
    let bw = bandwidth_gbps?;
    if weights_bytes == 0 || !bw.is_finite() || bw <= 0.0 {
        return None;
    }
    Some((bw * 1e9 / weights_bytes as f64 * EFFICIENCY) as f32)
}

pub(super) fn split_tokens_per_second(
    gpu_bytes: u64,
    gpu_bandwidth_gbps: Option<f64>,
    cpu_bytes: u64,
    cpu_bandwidth_gbps: Option<f64>,
) -> Option<f32> {
    fn read_seconds(bytes: u64, bandwidth_gbps: Option<f64>) -> Option<f64> {
        if bytes == 0 {
            return Some(0.0);
        }
        let bandwidth = bandwidth_gbps.filter(|b| b.is_finite() && *b > 0.0)?;
        Some(bytes as f64 / (bandwidth * 1e9))
    }

    let seconds =
        read_seconds(gpu_bytes, gpu_bandwidth_gbps)? + read_seconds(cpu_bytes, cpu_bandwidth_gbps)?;
    (seconds > 0.0).then_some((EFFICIENCY / seconds) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formula() {
        // 100 GB/s over 4 GB of weights: 25 t/s theoretical, 16.25 with 0.65 efficiency.
        let t = tokens_per_second(Some(100.0), 4_000_000_000).unwrap();
        assert!((t - 16.25).abs() < 1e-3, "{t}");
    }

    #[test]
    fn unknown_inputs() {
        assert_eq!(tokens_per_second(None, 1), None);
        assert_eq!(tokens_per_second(Some(100.0), 0), None);
        assert_eq!(tokens_per_second(Some(0.0), 1), None);
        assert_eq!(tokens_per_second(Some(f64::NAN), 1), None);
    }
}
