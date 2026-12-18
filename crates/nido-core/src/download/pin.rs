//! Per-download revision sidecar (audit #11, item 9).
//!
//! A download is pinned to one repository commit so that every file and every resumed
//! request sees the same bytes, even if `main` moves meanwhile. The sidecar lives in the job
//! directory next to the partial files and records the commit plus, per file, the size and
//! the expected SHA-256 (the LFS oid). It contains no credentials and no signed URLs.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::catalog::is_commit_sha;

/// File name of the sidecar inside the job directory.
pub(crate) const PIN_FILE: &str = "revision.json";
const PIN_VERSION: u32 = 1;

/// What the server announced for one file at the pinned commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PinnedFile {
    pub size: u64,
    pub sha256: Option<String>,
}

/// Revision sidecar of one download job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Pin {
    version: u32,
    pub commit: String,
    pub files: BTreeMap<String, PinnedFile>,
}

impl Pin {
    pub(crate) fn new(commit: String) -> Self {
        Self {
            version: PIN_VERSION,
            commit,
            files: BTreeMap::new(),
        }
    }

    fn path(dir: &Path) -> PathBuf {
        dir.join(PIN_FILE)
    }

    /// Reads the sidecar; a missing, unreadable or invalid one counts as absent (legacy job).
    pub(crate) async fn load(dir: &Path) -> Option<Pin> {
        let bytes = tokio::fs::read(Self::path(dir)).await.ok()?;
        let pin: Pin = serde_json::from_slice(&bytes).ok()?;
        (pin.version == PIN_VERSION && is_commit_sha(&pin.commit)).then_some(pin)
    }

    /// Writes the sidecar atomically (temporary file, then rename).
    pub(crate) async fn save(&self, dir: &Path) -> std::io::Result<()> {
        let json = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        let target = Self::path(dir);
        let tmp = dir.join(format!("{PIN_FILE}.tmp"));
        tokio::fs::write(&tmp, json).await?;
        tokio::fs::rename(&tmp, &target).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMMIT: &str = "9217f5db79a29953eb74d5343926648285ec7e67";

    #[tokio::test]
    async fn sidecar_round_trips_and_rejects_garbage() {
        let dir = tempfile::tempdir().unwrap();
        assert!(Pin::load(dir.path()).await.is_none());
        let mut pin = Pin::new(COMMIT.to_string());
        pin.files.insert(
            "a/m.gguf".into(),
            PinnedFile {
                size: 42,
                sha256: Some("ab".repeat(32)),
            },
        );
        pin.save(dir.path()).await.unwrap();
        assert_eq!(Pin::load(dir.path()).await, Some(pin));

        tokio::fs::write(dir.path().join(PIN_FILE), b"{not json")
            .await
            .unwrap();
        assert!(Pin::load(dir.path()).await.is_none());
        let bad = serde_json::json!({"version": 1, "commit": "main", "files": {}});
        tokio::fs::write(dir.path().join(PIN_FILE), bad.to_string())
            .await
            .unwrap();
        assert!(
            Pin::load(dir.path()).await.is_none(),
            "only real commit ids are accepted"
        );
    }
}
