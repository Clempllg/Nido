//! Bundled snapshot of the recommended repositories (audit #11, issue #15): repository
//! details and quantization listings captured from Hugging Face and shipped with the app, so
//! the first Recommended screen needs no network request. The background refresh replaces
//! entries with live data over time.
//!
//! Regenerate with `scripts/build-recommended-snapshot.sh` (a capture tool, never run by tests).

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use super::models::ModelDetails;

/// On-disk form of the snapshot.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotFile {
    /// Capture date (ISO 8601), informational.
    pub generated_at: String,
    /// One entry per recommended repository (README omitted).
    pub entries: Vec<ModelDetails>,
}

impl SnapshotFile {
    /// Pretty JSON with a trailing newline, as committed in `recommend_snapshot.json`.
    pub fn to_json_pretty(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self).map(|s| s + "\n")
    }
}

/// Recommended-repository metadata indexed by lowercase repository id.
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    generated_at: String,
    by_repo: HashMap<String, ModelDetails>,
}

impl Snapshot {
    /// The snapshot bundled in the binary (empty if the JSON were ever invalid; a unit test
    /// guards it).
    pub fn bundled() -> &'static Snapshot {
        static BUNDLED: OnceLock<Snapshot> = OnceLock::new();
        BUNDLED.get_or_init(|| {
            serde_json::from_str::<SnapshotFile>(include_str!("recommend_snapshot.json"))
                .map(Snapshot::from_file)
                .unwrap_or_default()
        })
    }

    /// Builds a snapshot from a parsed file.
    pub fn from_file(file: SnapshotFile) -> Self {
        Self::new(file.generated_at, file.entries)
    }

    /// Builds a snapshot from entries (tests, capture tool).
    pub fn new(generated_at: String, entries: Vec<ModelDetails>) -> Self {
        let by_repo = entries
            .into_iter()
            .map(|mut d| {
                d.stale = false;
                d.readme_markdown = None;
                (d.summary.repo_id.to_lowercase(), d)
            })
            .collect();
        Self {
            generated_at,
            by_repo,
        }
    }

    /// An empty snapshot.
    pub fn empty() -> Self {
        Self::default()
    }

    /// Capture date of the snapshot.
    pub fn generated_at(&self) -> &str {
        &self.generated_at
    }

    /// Details of one repository, case-insensitive.
    pub fn get(&self, repo_id: &str) -> Option<&ModelDetails> {
        self.by_repo.get(&repo_id.to_lowercase())
    }

    /// Number of repositories.
    pub fn len(&self) -> usize {
        self.by_repo.len()
    }

    /// True when the snapshot has no entry.
    pub fn is_empty(&self) -> bool {
        self.by_repo.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::seeds;

    #[test]
    fn bundled_snapshot_covers_every_seed_with_usable_data() {
        let snapshot = Snapshot::bundled();
        assert!(!snapshot.generated_at().is_empty());
        let s = seeds();
        for repo in s
            .general
            .iter()
            .chain(&s.coding)
            .chain(&s.small_fast)
            .chain(&s.reasoning)
        {
            let d = snapshot
                .get(repo)
                .unwrap_or_else(|| panic!("{repo} missing"));
            assert_eq!(d.summary.repo_id.to_lowercase(), repo.to_lowercase());
            assert!(!d.variants.is_empty(), "{repo} has no variants");
            assert!(d.readme_markdown.is_none() && !d.stale);
        }
        assert_eq!(snapshot.len(), seeds_count());
    }

    fn seeds_count() -> usize {
        let s = seeds();
        s.general.len() + s.coding.len() + s.small_fast.len() + s.reasoning.len()
    }

    #[test]
    fn lookup_is_case_insensitive_and_secret_free() {
        let snapshot = Snapshot::bundled();
        assert!(snapshot.get("QWEN/qwen2.5-0.5b-instruct-gguf").is_some());
        let raw = include_str!("recommend_snapshot.json");
        for needle in ["hf_", "X-Amz", "Signature=", "Bearer "] {
            assert!(!raw.contains(needle), "snapshot contains {needle}");
        }
    }
}
