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
