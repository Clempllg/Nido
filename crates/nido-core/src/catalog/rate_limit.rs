//! Shared Hugging Face rate-limit observations.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use reqwest::header::HeaderMap;

/// The latest known budget and deadline for a named server bucket.
#[derive(Debug, Clone, Default)]
pub struct Bucket {
    /// Requests left in the current window, when advertised.
    pub remaining: Option<u64>,
    /// Maximum requests per window, when advertised.
    pub quota: Option<u64>,
    /// Window length, when advertised.
    pub window: Option<Duration>,
    /// Time until the current window resets, when advertised.
    pub reset: Option<Duration>,
    /// Monotonic end of the observed window.
    pub reset_at: Option<Instant>,
    /// Earliest time at which requests may resume.
    pub blocked_until: Option<Instant>,
}

/// Cloneable shared collection of independent server buckets.
#[derive(Debug, Clone, Default)]
pub struct RateLimits(Arc<Mutex<HashMap<String, Bucket>>>);

fn parameters(value: &str) -> impl Iterator<Item = &str> {
    value.split(';').map(str::trim)
}

fn number(value: &str, key: &str) -> Option<u64> {
    parameters(value)
        .filter_map(|part| part.split_once('='))
        .find(|(name, _)| name.trim().eq_ignore_ascii_case(key))
        .and_then(|(_, value)| value.trim().trim_matches('"').parse().ok())
}

fn name(value: &str) -> Option<&str> {
    parameters(value).find_map(|part| {
        let part = part.trim();
        (part.starts_with('"') && part.ends_with('"') && part.len() > 2)
            .then(|| &part[1..part.len() - 1])
    })
}

/// Reads a reset time for the named bucket from the current response only.
pub fn response_reset(headers: &HeaderMap, bucket: &str) -> Option<Duration> {
    headers
        .get_all("ratelimit")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|value| value.split(','))
        .find(|item| name(item).is_some_and(|n| n.eq_ignore_ascii_case(bucket)))
        .and_then(|item| number(item, "t"))
        .map(Duration::from_secs)
}

/// Reads the remaining budget of the named bucket from the current response only.
pub fn response_remaining(headers: &HeaderMap, bucket: &str) -> Option<u64> {
    headers
        .get_all("ratelimit")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|value| value.split(','))
        .find(|item| name(item).is_some_and(|n| n.eq_ignore_ascii_case(bucket)))
        .and_then(|item| number(item, "r"))
}

impl RateLimits {
    /// Incorporates response headers without replacing fields absent from a response.
    pub fn observe(&self, headers: &HeaderMap) {
        let mut buckets = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for value in headers
            .get_all("ratelimit")
            .iter()
            .filter_map(|v| v.to_str().ok())
        {
            for item in value.split(',') {
                if let Some(bucket_name) = name(item) {
                    let bucket = buckets.entry(bucket_name.to_ascii_lowercase()).or_default();
                    if let Some(remaining) = number(item, "r") {
                        bucket.remaining = Some(remaining);
                    }
                    if let Some(reset) = number(item, "t") {
                        bucket.reset = Some(Duration::from_secs(reset));
                        bucket.reset_at = Instant::now().checked_add(Duration::from_secs(reset));
                    }
                }
            }
        }
        for value in headers
            .get_all("ratelimit-policy")
            .iter()
            .filter_map(|v| v.to_str().ok())
        {
            for item in value.split(',') {
                let names: Vec<_> = parameters(item)
                    .filter_map(|part| {
                        let part = part.trim();
                        (part.starts_with('"') && part.ends_with('"') && part.len() > 2)
                            .then(|| &part[1..part.len() - 1])
                    })
                    .collect();
                if let Some(bucket_name) = names.last() {
                    let bucket = buckets.entry(bucket_name.to_ascii_lowercase()).or_default();
                    if let Some(quota) = number(item, "q") {
                        bucket.quota = Some(quota);
                    }
                    if let Some(window) = number(item, "w") {
                        bucket.window = Some(Duration::from_secs(window));
                    }
                }
            }
        }
    }

    /// Returns a snapshot of a bucket, if observed.
    pub fn bucket(&self, name: &str) -> Option<Bucket> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&name.to_ascii_lowercase())
            .cloned()
    }

    /// Longest remaining block over the named buckets, for display only.
    ///
    /// Buckets stay independent for enforcement; this only reports the
    /// furthest deadline so a countdown reflects any active cooldown.
    pub fn max_blocked_remaining(&self, names: &[&str], now: Instant) -> Duration {
        let buckets = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        names
            .iter()
            .filter_map(|name| buckets.get(&name.to_ascii_lowercase())?.blocked_until)
            .filter_map(|until| until.checked_duration_since(now))
            .max()
            .unwrap_or_default()
    }

    /// Extends a bucket's blocked deadline without shortening an existing block.
    pub fn block_until(&self, name: &str, until: Instant) {
        let mut buckets = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let bucket = buckets.entry(name.to_ascii_lowercase()).or_default();
        bucket.blocked_until = Some(bucket.blocked_until.map_or(until, |old| old.max(until)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_headers(fixture: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for line in fixture.lines() {
            if let Some((name, value)) = line.split_once(':') {
                if name.eq_ignore_ascii_case("ratelimit")
                    || name.eq_ignore_ascii_case("ratelimit-policy")
                {
                    headers.insert(
                        reqwest::header::HeaderName::from_bytes(name.as_bytes()).unwrap(),
                        value.trim().parse().unwrap(),
                    );
                }
            }
        }
        headers
    }

    #[test]
    fn parses_recorded_api_and_resolver_headers() {
        let limits = RateLimits::default();
        limits.observe(&fixture_headers(include_str!(
            "../../tests/fixtures/hf/api/a2_429.headers"
        )));
        limits.observe(&fixture_headers(include_str!(
            "../../tests/fixtures/hf/api/a1_raw.headers"
        )));
        let api = limits.bucket("api").unwrap();
        assert_eq!(
            (api.remaining, api.quota, api.reset, api.window),
            (
                Some(0),
                Some(500),
                Some(Duration::from_secs(151)),
                Some(Duration::from_secs(300))
            )
        );
        assert_eq!(limits.bucket("resolvers").unwrap().quota, Some(3000));
    }

    #[test]
    fn remaining_is_read_per_bucket_from_the_current_response() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "ratelimit",
            "\"api\";r=0;t=12, \"resolvers\";r=7;t=30".parse().unwrap(),
        );
        assert_eq!(response_remaining(&headers, "api"), Some(0));
        assert_eq!(response_remaining(&headers, "resolvers"), Some(7));
        assert_eq!(response_remaining(&headers, "other"), None);
    }

    #[test]
    fn shared_deadlines_do_not_shorten_or_cross_buckets() {
        let limits = RateLimits::default();
        let clone = limits.clone();
        let now = Instant::now();
        limits.block_until("api", now + Duration::from_secs(5));
        clone.block_until("api", now + Duration::from_secs(1));
        assert_eq!(
            clone.bucket("api").unwrap().blocked_until,
            Some(now + Duration::from_secs(5))
        );
        assert!(clone.bucket("resolvers").is_none());
    }

    #[test]
    fn blocking_one_bucket_leaves_the_other_unblocked() {
        let limits = RateLimits::default();
        let now = Instant::now();
        limits.block_until("resolvers", now + Duration::from_secs(9));
        assert!(limits.bucket("api").is_none());
        assert_eq!(limits.max_blocked_remaining(&["api"], now), Duration::ZERO);
    }

    #[test]
    fn countdown_takes_the_longest_remaining_block() {
        let now = Instant::now();
        let names = ["api", "resolvers"];
        let none = RateLimits::default();
        assert_eq!(none.max_blocked_remaining(&names, now), Duration::ZERO);

        let api_only = RateLimits::default();
        api_only.block_until("api", now + Duration::from_secs(4));
        assert_eq!(
            api_only.max_blocked_remaining(&names, now),
            Duration::from_secs(4)
        );

        let resolvers_only = RateLimits::default();
        resolvers_only.block_until("resolvers", now + Duration::from_secs(7));
        assert_eq!(
            resolvers_only.max_blocked_remaining(&names, now),
            Duration::from_secs(7)
        );

        let both = RateLimits::default();
        both.block_until("api", now + Duration::from_secs(4));
        both.block_until("resolvers", now + Duration::from_secs(7));
        assert_eq!(
            both.max_blocked_remaining(&names, now),
            Duration::from_secs(7)
        );

        let expired = RateLimits::default();
        expired.block_until("api", now);
        assert_eq!(
            expired.max_blocked_remaining(&names, now + Duration::from_secs(1)),
            Duration::ZERO
        );
    }
}
