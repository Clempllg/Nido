//! Minimal Hugging Face file listing, enough for `nido-cli estimate`.
//!
//! The full catalog client (search, caching, rate limiting, §4.4) arrives in M3 and will
//! supersede this module.

use std::fmt;

use serde::Deserialize;

use crate::estimate::{Quant, VariantInput};
use crate::gguf::parse_split;

/// Default Hugging Face base URL.
pub const HF_BASE_URL: &str = "https://huggingface.co";

/// Errors raised by the Hugging Face client.
#[derive(Debug, thiserror::Error)]
pub enum HfError {
    /// Network or HTTP transport error.
    #[error("network error: {0}")]
    Network(#[from] reqwest::Error),
    /// The repository does not exist.
    #[error("repository `{0}` not found")]
    NotFound(String),
    /// The repository is gated or private and needs a token.
    #[error("repository `{0}` requires authentication")]
    Unauthorized(String),
    /// Any other unexpected HTTP status.
    #[error("unexpected HTTP status {0}")]
    Status(u16),
    /// The response could not be parsed.
    #[error("invalid response: {0}")]
    Parse(String),
}

/// One `.gguf` file of a repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GgufFile {
    /// Path inside the repository.
    pub path: String,
    /// Size in bytes.
    pub size: u64,
    /// SHA-256 from LFS, when available.
    pub sha256: Option<String>,
    /// `(index, total)` for split models.
    pub split: Option<(u32, u32)>,
}

/// A quantization with all its files (split parts merged).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuantFiles {
    /// Quantization.
    pub quant: Quant,
    /// Files sorted by path; for split models, part 1 first.
    pub files: Vec<GgufFile>,
    /// Sum of file sizes.
    pub total_size: u64,
}

impl QuantFiles {
    /// The file whose header holds the metadata (part 1 for split models).
    pub fn metadata_file(&self) -> Option<&GgufFile> {
        self.files.first()
    }

    /// Conversion for [`crate::estimate::best_variant`].
    pub fn as_variant_input(&self) -> VariantInput {
        VariantInput {
            quant: self.quant.clone(),
            weights_bytes: self.total_size,
        }
    }
}

#[derive(Deserialize)]
struct TreeEntry {
    #[serde(rename = "type")]
    kind: String,
    path: String,
    #[serde(default)]
    size: u64,
    lfs: Option<LfsInfo>,
}

#[derive(Deserialize)]
struct LfsInfo {
    oid: String,
}

/// Parses the JSON of `GET /api/models/{repo}/tree/main?recursive=true` into grouped
/// quantizations. Ignores `mmproj*` files, non-GGUF files and files without a quant name.
pub fn parse_tree(json: &str) -> Result<Vec<QuantFiles>, HfError> {
    let entries: Vec<TreeEntry> =
        serde_json::from_str(json).map_err(|e| HfError::Parse(e.to_string()))?;
    let mut groups: Vec<QuantFiles> = Vec::new();
    for e in entries {
        if e.kind != "file" || !e.path.to_ascii_lowercase().ends_with(".gguf") {
            continue;
        }
        let file_name = e.path.rsplit('/').next().unwrap_or(&e.path);
        if file_name.to_ascii_lowercase().starts_with("mmproj") {
            continue;
        }
        let Some(quant) = Quant::parse(&e.path) else {
            continue;
        };
        let file = GgufFile {
            split: parse_split(file_name),
            sha256: e.lfs.map(|l| l.oid),
            size: e.size,
            path: e.path,
        };
        match groups
            .iter_mut()
            .find(|g| g.quant == quant && same_split_set(g.files.first(), &file))
        {
            Some(g) => {
                g.total_size += file.size;
                g.files.push(file);
            }
            None => groups.push(QuantFiles {
                quant,
                total_size: file.size,
                files: vec![file],
            }),
        }
    }
    for g in &mut groups {
        g.files.sort_by(|a, b| a.path.cmp(&b.path));
    }
    groups.sort_by(|a, b| a.quant.as_str().cmp(b.quant.as_str()));
    Ok(groups)
}

/// Two files belong to the same group when both are split parts of the same set (same
/// directory and prefix), or when neither is split and they have the same path.
fn same_split_set(existing: Option<&GgufFile>, new: &GgufFile) -> bool {
    let Some(existing) = existing else {
        return false;
    };
    match (existing.split, new.split) {
        (Some((_, t1)), Some((_, t2))) => {
            t1 == t2 && split_prefix(&existing.path) == split_prefix(&new.path)
        }
        _ => false,
    }
}

fn split_prefix(path: &str) -> &str {
    path.rfind("-of-")
        .and_then(|i| path[..i].rfind('-'))
        .map_or(path, |i| &path[..i])
}

/// Percent-encodes a repository path (keeps `/`).
fn encode_path(path: &str) -> String {
    let mut out = String::new();
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b'/') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Minimal Hugging Face client. The optional token is only ever sent as an `Authorization`
/// header; it is never logged and is redacted from `Debug`.
#[derive(Clone)]
pub struct HfClient {
    http: reqwest::Client,
    base_url: String,
    token: Option<String>,
    user_agent: String,
}

impl fmt::Debug for HfClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HfClient")
            .field("base_url", &self.base_url)
            .field("token", &self.token.as_ref().map(|_| "<redacted>"))
            .finish_non_exhaustive()
    }
}

impl HfClient {
    /// Creates a client against `https://huggingface.co`.
    pub fn new(token: Option<String>) -> Result<Self, HfError> {
        Self::with_base_url(HF_BASE_URL, token)
    }

    /// Creates a client against a custom base URL (tests).
    pub fn with_base_url(base_url: &str, token: Option<String>) -> Result<Self, HfError> {
        Ok(Self {
            http: reqwest::Client::builder().build()?,
            base_url: base_url.trim_end_matches('/').to_string(),
            token,
            user_agent: user_agent(),
        })
    }

    /// The `User-Agent` sent with every request.
    pub fn user_agent(&self) -> &str {
        &self.user_agent
    }

    /// The token, for callers that need to forward it to a ranged GGUF read.
    pub fn token(&self) -> Option<&str> {
        self.token.as_deref()
    }

    /// `GET {base}/{repo_id}/resolve/main/{path}`.
    pub fn resolve_url(&self, repo_id: &str, path: &str) -> String {
        format!(
            "{}/{repo_id}/resolve/main/{}",
            self.base_url,
            encode_path(path)
        )
    }

    /// Lists the GGUF quantizations of a repository.
    pub async fn list_quants(&self, repo_id: &str) -> Result<Vec<QuantFiles>, HfError> {
        let url = format!(
            "{}/api/models/{repo_id}/tree/main?recursive=true",
            self.base_url
        );
        let mut req = self
            .http
            .get(url)
            .header(reqwest::header::USER_AGENT, &self.user_agent);
        if let Some(t) = &self.token {
            req = req.bearer_auth(t);
        }
        let resp = req.send().await?;
        match resp.status().as_u16() {
            200 => parse_tree(&resp.text().await?),
            404 => Err(HfError::NotFound(repo_id.to_string())),
            401 | 403 => Err(HfError::Unauthorized(repo_id.to_string())),
            other => Err(HfError::Status(other)),
        }
    }
}

fn user_agent() -> String {
    format!(
        "Nido/{} (+{})",
        env!("CARGO_PKG_VERSION"),
        env!("CARGO_PKG_REPOSITORY")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(entries: &[(&str, u64)]) -> String {
        let items: Vec<String> = entries
            .iter()
            .map(|(p, s)| format!(r#"{{"type":"file","path":"{p}","size":{s}}}"#))
            .collect();
        format!("[{}]", items.join(","))
    }

    #[test]
    fn groups_split_parts_and_ignores_mmproj() {
        let json = tree(&[
            ("README.md", 10),
            ("mmproj-F16.gguf", 999),
            ("m-Q4_K_M-00001-of-00002.gguf", 100),
            ("m-Q4_K_M-00002-of-00002.gguf", 50),
            ("m-Q8_0.gguf", 200),
            ("weird.gguf", 5),
        ]);
        let g = parse_tree(&json).unwrap();
        assert_eq!(g.len(), 2);
        let q4 = g.iter().find(|g| g.quant.as_str() == "Q4_K_M").unwrap();
        assert_eq!(q4.total_size, 150);
        assert_eq!(q4.files.len(), 2);
        assert_eq!(q4.metadata_file().unwrap().split, Some((1, 2)));
        let q8 = g.iter().find(|g| g.quant.as_str() == "Q8_0").unwrap();
        assert_eq!(q8.files.len(), 1);
    }

    #[test]
    fn resolve_url_encodes() {
        let c = HfClient::with_base_url("https://example.test/", None).unwrap();
        assert_eq!(
            c.resolve_url("a/b", "dir/my file.gguf"),
            "https://example.test/a/b/resolve/main/dir/my%20file.gguf"
        );
    }

    #[test]
    fn debug_redacts_token() {
        let c = HfClient::new(Some("hf_secret".into())).unwrap();
        assert!(!format!("{c:?}").contains("hf_secret"));
    }
}
