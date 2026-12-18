//! Rating thresholds and logic (SPEC §4.3).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// `Good` requires memory use at most this percentage of the budget.
pub const GOOD_MAX_MEMORY_PERCENT: u64 = 70;
/// `Good` requires at least this many tokens per second.
pub const GOOD_MIN_TPS: f32 = 20.0;
/// `Fair` requires memory use at most this percentage of the budget.
pub const FAIR_MAX_MEMORY_PERCENT: u64 = 90;
/// `Fair` requires at least this many tokens per second.
pub const FAIR_MIN_TPS: f32 = 8.0;

/// How well a model runs on this Mac.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum Rating {
    /// Fits comfortably and runs fast.
    Good,
    /// Fits, but tight or slower.
    Fair,
    /// Fits barely or runs slowly.
    Poor,
    /// Exceeds the memory budget.
    WontFit,
}

/// Computes the rating. Memory comparisons are exact (integer arithmetic) so that the
/// boundaries (`total == 70 %` of the budget, etc.) are inclusive without float error.
/// If `tokens_per_second` is `None`, only the memory conditions apply.
pub fn rate(total_bytes: u64, budget_bytes: u64, tokens_per_second: Option<f32>) -> Rating {
    if total_bytes > budget_bytes {
        return Rating::WontFit;
    }
    let within = |percent: u64| {
        u128::from(total_bytes) * 100 <= u128::from(budget_bytes) * u128::from(percent)
    };
    let fast_enough = |min: f32| tokens_per_second.map_or(true, |t| t >= min);
    if within(GOOD_MAX_MEMORY_PERCENT) && fast_enough(GOOD_MIN_TPS) {
        Rating::Good
    } else if within(FAIR_MAX_MEMORY_PERCENT) && fast_enough(FAIR_MIN_TPS) {
        Rating::Fair
    } else {
        Rating::Poor
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const B: u64 = 1000;

    #[test]
    fn wont_fit_boundary() {
        assert_eq!(rate(B + 1, B, Some(100.0)), Rating::WontFit);
        assert_ne!(rate(B, B, Some(100.0)), Rating::WontFit);
        assert_eq!(
            rate(B, B, Some(100.0)),
            Rating::Poor,
            "100 % of budget is Poor"
        );
        assert_eq!(rate(1, 0, None), Rating::WontFit);
    }

    #[test]
    fn good_memory_boundary() {
        assert_eq!(rate(700, B, Some(20.0)), Rating::Good, "exactly 70 %");
        assert_eq!(rate(701, B, Some(20.0)), Rating::Fair, "just above 70 %");
    }

    #[test]
    fn good_speed_boundary() {
        assert_eq!(rate(500, B, Some(20.0)), Rating::Good, "exactly 20 tps");
        assert_eq!(rate(500, B, Some(19.99)), Rating::Fair, "just below 20 tps");
    }

    #[test]
    fn fair_memory_boundary() {
        assert_eq!(rate(900, B, Some(50.0)), Rating::Fair, "exactly 90 %");
        assert_eq!(rate(901, B, Some(50.0)), Rating::Poor, "just above 90 %");
    }

    #[test]
    fn fair_speed_boundary() {
        assert_eq!(rate(800, B, Some(8.0)), Rating::Fair, "exactly 8 tps");
        assert_eq!(rate(800, B, Some(7.99)), Rating::Poor, "just below 8 tps");
        assert_eq!(
            rate(100, B, Some(7.99)),
            Rating::Poor,
            "low memory but slow"
        );
        assert_eq!(rate(100, B, Some(0.0)), Rating::Poor);
    }

    #[test]
    fn without_speed_only_memory_counts() {
        assert_eq!(rate(700, B, None), Rating::Good);
        assert_eq!(rate(701, B, None), Rating::Fair);
        assert_eq!(rate(900, B, None), Rating::Fair);
        assert_eq!(rate(901, B, None), Rating::Poor);
        assert_eq!(rate(1001, B, None), Rating::WontFit);
    }

    #[test]
    fn no_overflow_with_huge_values() {
        assert_eq!(rate(u64::MAX, u64::MAX, Some(30.0)), Rating::Poor);
        assert_eq!(rate(u64::MAX / 2, u64::MAX, Some(30.0)), Rating::Good);
    }
}
