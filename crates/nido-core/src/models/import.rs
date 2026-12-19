//! Discovery of GGUF files already on the Mac (Ollama, LM Studio, Hugging Face cache, a folder
//! chosen by the user) so they can be registered in place, without copying or downloading.
//!
//! Scanning is read-only: it lists directories and reads GGUF headers, nothing else.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::{InstalledFile, ModelSource};
use crate::estimate::Quant;
use crate::gguf::{self, GgufMetadata};

/// Deepest directory level followed while looking for `.gguf` files.
const MAX_DEPTH: usize = 6;

/// Media type of the GGUF layer in an Ollama manifest.
const OLLAMA_MODEL_LAYER: &str = "application/vnd.ollama.image.model";

/// Errors raised while importing.
#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    /// The key does not belong to the last scan (the UI must scan again).
    #[error("`{0}` was not found by the last scan")]
    UnknownCandidate(String),
}

/// Folders searched for existing models. `None` / empty entries are skipped.
#[derive(Debug, Clone, Default)]
pub struct StoreRoots {
    /// Ollama's models folder (holds `manifests/` and `blobs/`).
    pub ollama: Option<PathBuf>,
    /// LM Studio models folders (`<publisher>/<repo>/<file>.gguf`).
    pub lmstudio: Vec<PathBuf>,
    /// Hugging Face hub cache (`models--<org>--<name>/snapshots/<rev>/...`).
    pub hf_cache: Option<PathBuf>,
    /// A folder picked by the user.
    pub custom: Option<PathBuf>,
}

/// The well-known store locations of a user. `env` reads environment variables
/// (`OLLAMA_MODELS`, `HF_HUB_CACHE`, `HF_HOME`) so tests can inject them.
pub fn default_store_roots(home: &Path, env: &dyn Fn(&str) -> Option<String>) -> StoreRoots {
    let ollama = env("OLLAMA_MODELS")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".ollama").join("models"));
    let hf_cache = env("HF_HUB_CACHE")
        .map(PathBuf::from)
        .or_else(|| env("HF_HOME").map(|h| PathBuf::from(h).join("hub")))
        .unwrap_or_else(|| home.join(".cache").join("huggingface").join("hub"));
    StoreRoots {
        ollama: Some(ollama),
        lmstudio: vec![
            home.join(".lmstudio").join("models"),
            home.join(".cache").join("lm-studio").join("models"),
        ],
        hf_cache: Some(hf_cache),
        custom: None,
    }
}

/// A model file set found on disk, ready to be registered.
#[derive(Debug, Clone)]
pub struct FoundModel {
    /// Stable key: absolute path of the first file.
    pub key: String,
    /// Where it was found.
    pub source: ModelSource,
    /// Id it will get once registered.
    pub id: String,
    /// `author/name` (or a synthetic equivalent).
    pub repo_id: String,
    /// Human-readable name.
    pub display_name: String,
    /// Quantization.
    pub quant: Quant,
    /// Files (first part first) with absolute paths.
    pub files: Vec<InstalledFile>,
    /// Sum of file sizes.
    pub total_bytes: u64,
    /// GGUF header metadata of the first file.
    pub metadata: GgufMetadata,
}

/// Outcome of a scan.
#[derive(Debug, Clone, Default)]
pub struct ScanReport {
    /// Models found.
    pub found: Vec<FoundModel>,
    /// `.gguf` files that could not be read as a usable model (corrupt, incomplete, unknown).
    pub skipped: usize,
}

/// Result of an import.
#[derive(Debug, Clone, Default)]
pub struct ImportOutcome {
    /// Ids of the models registered.
    pub imported: Vec<String>,
}

/// Scans every configured store (blocking).
pub fn scan_stores(roots: &StoreRoots) -> ScanReport {
    let mut report = ScanReport::default();
    if let Some(dir) = roots.ollama.as_deref().filter(|d| d.is_dir()) {
        scan_ollama(dir, &mut report);
    }
    for dir in roots.lmstudio.iter().filter(|d| d.is_dir()) {
        scan_gguf_tree(dir, ModelSource::Lmstudio, &mut report);
    }
    if let Some(dir) = roots.hf_cache.as_deref().filter(|d| d.is_dir()) {
        scan_gguf_tree(dir, ModelSource::HfCache, &mut report);
    }
    if let Some(dir) = roots.custom.as_deref().filter(|d| d.is_dir()) {
        scan_gguf_tree(dir, ModelSource::Custom, &mut report);
    }
    dedupe(&mut report);
    report
}

/// Drops entries pointing at the same real file (e.g. a custom folder that is the LM Studio
/// folder) and makes ids unique.
fn dedupe(report: &mut ScanReport) {
    let mut paths = HashSet::new();
    let mut ids = HashSet::new();
    report.found.retain(|m| {
        let real = std::fs::canonicalize(&m.key).unwrap_or_else(|_| PathBuf::from(&m.key));
        paths.insert(real)
    });
    for m in &mut report.found {
        let base = m.id.clone();
        let mut n = 2;
        while !ids.insert(m.id.clone()) {
            m.id = format!("{base}#{n}");
            n += 1;
        }
    }
    report.found.sort_by(|a, b| {
        (a.source.as_str(), a.display_name.to_lowercase())
            .cmp(&(b.source.as_str(), b.display_name.to_lowercase()))
    });
}

#[derive(Deserialize)]
struct OllamaManifest {
    #[serde(default)]
    layers: Vec<OllamaLayer>,
}

#[derive(Deserialize)]
struct OllamaLayer {
    #[serde(rename = "mediaType")]
    media_type: String,
    digest: String,
}

/// Ollama keeps `manifests/<host>/<namespace>/<model>/<tag>` (JSON) and
/// `blobs/sha256-<hex>`; the layer with media type `application/vnd.ollama.image.model` is a
/// plain GGUF file.
fn scan_ollama(root: &Path, report: &mut ScanReport) {
    let manifests = root.join("manifests");
    let mut files = Vec::new();
    walk_files(&manifests, 0, 5, &mut files);
    files.sort();
    for manifest_path in files {
        let Ok(rel) = manifest_path.strip_prefix(&manifests) else {
            continue;
        };
        let parts: Vec<String> = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect();
        if parts.len() < 4 {
            continue;
        }
        let Some(manifest) = std::fs::read(&manifest_path)
            .ok()
            .and_then(|b| serde_json::from_slice::<OllamaManifest>(&b).ok())
        else {
            continue;
        };
        let Some(layer) = manifest
            .layers
            .iter()
            .find(|l| l.media_type == OLLAMA_MODEL_LAYER)
        else {
            continue;
        };
        let Some(hex) = layer.digest.strip_prefix("sha256:") else {
            continue;
        };
        // The digest becomes part of a path: accept hex only.
        if hex.is_empty() || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let blob = root.join("blobs").join(format!("sha256-{hex}"));
        let (host, ns) = (&parts[0], &parts[1]);
        let tag = &parts[parts.len() - 1];
        let model = parts[2..parts.len() - 1].join("/");
        let name = match (host.as_str(), ns.as_str()) {
            ("registry.ollama.ai", "library") => format!("{model}:{tag}"),
            ("registry.ollama.ai", _) => format!("{ns}/{model}:{tag}"),
            _ => format!("{host}/{ns}/{model}:{tag}"),
        };
        let Some((size, metadata)) = file_meta(&blob) else {
            report.skipped += 1;
            continue;
        };
        let quant = quant_from_file_type(metadata.file_type)
            .or_else(|| Quant::parse(tag))
            .unwrap_or_else(|| Quant::new("unknown"));
        push_found(
            report,
            ModelSource::Ollama,
            format!("ollama/{name}"),
            name,
            quant,
            vec![(blob, size)],
            metadata,
        );
    }
}

/// LM Studio, Hugging Face cache and custom folders: every `.gguf` file below the root.
fn scan_gguf_tree(root: &Path, source: ModelSource, report: &mut ScanReport) {
    let mut files = Vec::new();
    walk_files(root, 0, MAX_DEPTH, &mut files);
    files.sort();
    for path in files {
        let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else {
            continue;
        };
        if !name.to_ascii_lowercase().ends_with(".gguf") {
            continue;
        }
        // Vision projectors are not standalone models; later split parts belong to part 1.
        if name.to_ascii_lowercase().contains("mmproj") || gguf::is_secondary_split_part(&name) {
            continue;
        }
        let Some(parts) = split_parts(&path, &name) else {
            report.skipped += 1;
            continue;
        };
        let Some((size, metadata)) = file_meta(&path) else {
            report.skipped += 1;
            continue;
        };
        let (repo_id, display) = identify(root, &path, &name, source, &metadata);
        let quant = Quant::parse(&name)
            .or_else(|| quant_from_file_type(metadata.file_type))
            .unwrap_or_else(|| Quant::new("unknown"));
        let mut files = vec![(path.clone(), size)];
        files.extend(parts);
        push_found(report, source, repo_id, display, quant, files, metadata);
    }
}

/// The other parts of a split model in the same folder, or `None` when one is missing.
/// A non-split file yields an empty list.
fn split_parts(first: &Path, name: &str) -> Option<Vec<(PathBuf, u64)>> {
    let Some((1, total)) = gguf::parse_split(name) else {
        return Some(Vec::new());
    };
    let dir = first.parent()?;
    let mut parts = Vec::new();
    for index in 2..=total {
        let sibling = name.replacen("-00001-of-", &format!("-{index:05}-of-"), 1);
        let path = dir.join(sibling);
        let size = std::fs::metadata(&path).ok().filter(|m| m.is_file())?.len();
        parts.push((path, size));
    }
    Some(parts)
}

/// `(repo_id, display_name)` of a file found in a tree store.
fn identify(
    root: &Path,
    path: &Path,
    file_name: &str,
    source: ModelSource,
    meta: &GgufMetadata,
) -> (String, String) {
    let stem = file_name
        .rsplit_once('.')
        .map_or(file_name, |(s, _)| s)
        .to_string();
    let rel: Vec<String> = path
        .strip_prefix(root)
        .map(|r| {
            r.components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    match source {
        ModelSource::HfCache => {
            // `models--org--name/snapshots/<rev>/file.gguf`
            let repo = rel
                .first()
                .and_then(|d| d.strip_prefix("models--"))
                .map(|d| d.replacen("--", "/", 1));
            match repo {
                Some(repo) => {
                    let short = repo.rsplit('/').next().unwrap_or(&repo).to_string();
                    (repo, short)
                }
                None => (format!("local/{stem}"), stem),
            }
        }
        ModelSource::Lmstudio if rel.len() >= 3 => {
            (format!("{}/{}", rel[0], rel[1]), rel[1].clone())
        }
        _ => {
            let name = meta.name.clone().filter(|n| !n.trim().is_empty());
            (format!("local/{stem}"), name.unwrap_or(stem))
        }
    }
}

fn push_found(
    report: &mut ScanReport,
    source: ModelSource,
    repo_id: String,
    display_name: String,
    quant: Quant,
    files: Vec<(PathBuf, u64)>,
    metadata: GgufMetadata,
) {
    let files: Vec<InstalledFile> = files
        .into_iter()
        .map(|(p, size)| InstalledFile {
            path: p.to_string_lossy().into_owned(),
            size,
            sha256: None,
        })
        .collect();
    let Some(first) = files.first() else {
        return;
    };
    report.found.push(FoundModel {
        key: first.path.clone(),
        source,
        id: format!("{}:{repo_id}:{quant}", source.as_str()),
        total_bytes: files.iter().map(|f| f.size).sum(),
        repo_id,
        display_name,
        quant,
        files,
        metadata,
    });
}

/// Size and header of a GGUF file; `None` when unreadable or not a usable model.
fn file_meta(path: &Path) -> Option<(u64, GgufMetadata)> {
    let md = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
    let metadata = gguf::read_metadata_from_path(path).ok()?;
    Some((md.len(), metadata))
}

/// Regular files below `dir`, following symlinks (the Hugging Face cache is made of them) up to
/// `max_depth` levels. Hidden entries are ignored.
fn walk_files(dir: &Path, depth: usize, max_depth: usize, out: &mut Vec<PathBuf>) {
    if depth > max_depth {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            walk_files(&path, depth + 1, max_depth, out);
        } else if path.is_file() {
            out.push(path);
        }
    }
}

/// Quantization name for a `general.file_type` value (llama.cpp `llama_ftype`).
pub fn quant_from_file_type(file_type: Option<u32>) -> Option<Quant> {
    let name = match file_type? {
        0 => "F32",
        1 => "F16",
        2 => "Q4_0",
        3 => "Q4_1",
        7 => "Q8_0",
        8 => "Q5_0",
        9 => "Q5_1",
        10 => "Q2_K",
        11 => "Q3_K_S",
        12 => "Q3_K_M",
        13 => "Q3_K_L",
        14 => "Q4_K_S",
        15 => "Q4_K_M",
        16 => "Q5_K_S",
        17 => "Q5_K_M",
        18 => "Q6_K",
        19 => "IQ2_XXS",
        20 => "IQ2_XS",
        21 => "Q2_K_S",
        22 => "IQ3_XS",
        23 => "IQ3_XXS",
        24 => "IQ1_S",
        25 => "IQ4_NL",
        26 => "IQ3_S",
        27 => "IQ3_M",
        28 => "IQ2_S",
        29 => "IQ2_M",
        30 => "IQ4_XS",
        31 => "IQ1_M",
        32 => "BF16",
        38 => "MXFP4",
        _ => return None,
    };
    Some(Quant::new(name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gguf::test_util::{GgufBuilder, V};

    fn gguf_bytes(file_type: Option<u32>) -> Vec<u8> {
        let mut b = GgufBuilder::new(3)
            .kv("general.architecture", V::Str("llama".into()))
            .kv("general.name", V::Str("Tiny".into()))
            .kv("llama.block_count", V::U32(2))
            .kv("llama.embedding_length", V::U32(64))
            .kv("llama.attention.head_count", V::U32(4))
            .kv("llama.context_length", V::U32(2048));
        if let Some(t) = file_type {
            b = b.kv("general.file_type", V::U32(t));
        }
        b.build()
    }

    fn write(path: &Path, bytes: &[u8]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    #[test]
    fn scans_an_ollama_store_and_resolves_names_and_quants() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("models");
        let blob = root.join("blobs").join("sha256-abc123");
        write(&blob, &gguf_bytes(Some(15)));
        write(&root.join("blobs").join("sha256-def456"), b"not a model");
        let manifest = |digest: &str| {
            format!(
                r#"{{"schemaVersion":2,"layers":[
                {{"mediaType":"application/vnd.ollama.image.model","digest":"sha256:{digest}","size":1}},
                {{"mediaType":"application/vnd.ollama.image.template","digest":"sha256:ffff","size":1}}]}}"#
            )
        };
        write(
            &root.join("manifests/registry.ollama.ai/library/llama3.2/3b"),
            manifest("abc123").as_bytes(),
        );
        write(
            &root.join("manifests/registry.ollama.ai/someone/custom/latest"),
            manifest("def456").as_bytes(),
        );
        let report = scan_stores(&StoreRoots {
            ollama: Some(root.clone()),
            ..StoreRoots::default()
        });
        assert_eq!(report.skipped, 1, "the non-GGUF blob is skipped");
        assert_eq!(report.found.len(), 1);
        let m = &report.found[0];
        assert_eq!(m.display_name, "llama3.2:3b");
        assert_eq!(m.source, ModelSource::Ollama);
        assert_eq!(m.quant.as_str(), "Q4_K_M");
        assert_eq!(m.files[0].path, blob.to_string_lossy());
        assert_eq!(m.metadata.architecture, "llama");
        assert_eq!(m.id, "ollama:ollama/llama3.2:3b:Q4_K_M");
    }

    #[test]
    fn rejects_manifest_digests_that_are_not_hex() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(&root.join("blobs").join("sha256-aa"), &gguf_bytes(None));
        write(
            &root.join("manifests/registry.ollama.ai/library/x/y"),
            br#"{"layers":[{"mediaType":"application/vnd.ollama.image.model","digest":"sha256:../../etc/passwd"}]}"#,
        );
        let report = scan_stores(&StoreRoots {
            ollama: Some(root.to_path_buf()),
            ..StoreRoots::default()
        });
        assert!(report.found.is_empty());
    }

    #[test]
    fn scans_lm_studio_hf_cache_and_custom_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let lm = tmp.path().join("lm");
        write(
            &lm.join("acme/Tiny-GGUF/Tiny-Q5_K_M.gguf"),
            &gguf_bytes(None),
        );
        write(
            &lm.join("acme/Tiny-GGUF/mmproj-F16.gguf"),
            &gguf_bytes(None),
        );
        let hf = tmp.path().join("hub");
        let snap = hf.join("models--org--Name-GGUF/snapshots/rev1");
        let real = hf.join("models--org--Name-GGUF/blobs/hash1");
        write(&real, &gguf_bytes(Some(18)));
        std::fs::create_dir_all(&snap).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&real, snap.join("Name-Q6_K.gguf")).unwrap();
        // Windows Hugging Face caches can store regular files when symlinks are unavailable.
        #[cfg(not(unix))]
        std::fs::copy(&real, snap.join("Name-Q6_K.gguf")).unwrap();
        let custom = tmp.path().join("mine");
        write(&custom.join("sub/other.gguf"), &gguf_bytes(Some(7)));
        write(&custom.join("sub/readme.txt"), b"hi");
        write(&custom.join("sub/broken.gguf"), b"nope");
        let report = scan_stores(&StoreRoots {
            lmstudio: vec![lm.clone()],
            hf_cache: Some(hf),
            custom: Some(custom),
            ..StoreRoots::default()
        });
        assert_eq!(report.skipped, 1);
        let by = |s: ModelSource| report.found.iter().find(|m| m.source == s).unwrap();
        let lmm = by(ModelSource::Lmstudio);
        assert_eq!(lmm.repo_id, "acme/Tiny-GGUF");
        assert_eq!(lmm.quant.as_str(), "Q5_K_M");
        let hfm = by(ModelSource::HfCache);
        assert_eq!(hfm.repo_id, "org/Name-GGUF");
        assert_eq!(hfm.quant.as_str(), "Q6_K");
        assert!(hfm.files[0].path.ends_with("Name-Q6_K.gguf"));
        let cm = by(ModelSource::Custom);
        assert_eq!(cm.quant.as_str(), "Q8_0");
        assert_eq!(cm.display_name, "Tiny");
        assert_eq!(
            report.found.len(),
            3,
            "mmproj and broken files are not models"
        );
    }

    #[test]
    fn split_models_list_every_part_and_incomplete_sets_are_skipped() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        write(&dir.join("m-Q4_K_M-00001-of-00002.gguf"), &gguf_bytes(None));
        write(&dir.join("m-Q4_K_M-00002-of-00002.gguf"), b"part two");
        write(&dir.join("z-Q4_K_M-00001-of-00002.gguf"), &gguf_bytes(None));
        let report = scan_stores(&StoreRoots {
            custom: Some(dir.to_path_buf()),
            ..StoreRoots::default()
        });
        assert_eq!(report.found.len(), 1);
        assert_eq!(report.found[0].files.len(), 2);
        assert_eq!(report.skipped, 1);
        assert_eq!(
            report.found[0].total_bytes,
            report.found[0].files.iter().map(|f| f.size).sum::<u64>()
        );
    }

    #[test]
    fn the_same_file_in_two_stores_is_listed_once() {
        let tmp = tempfile::tempdir().unwrap();
        let lm = tmp.path().join("lm");
        write(&lm.join("a/b/m-Q4_K_M.gguf"), &gguf_bytes(None));
        let report = scan_stores(&StoreRoots {
            lmstudio: vec![lm.clone()],
            custom: Some(lm),
            ..StoreRoots::default()
        });
        assert_eq!(report.found.len(), 1);
    }

    #[test]
    fn default_roots_honour_environment_overrides() {
        let home = Path::new("/h");
        let none = default_store_roots(home, &|_| None);
        assert_eq!(none.ollama.unwrap(), Path::new("/h/.ollama/models"));
        assert_eq!(none.lmstudio.len(), 2);
        assert_eq!(
            none.hf_cache.unwrap(),
            Path::new("/h/.cache/huggingface/hub")
        );
        let env = |k: &str| (k == "OLLAMA_MODELS").then(|| "/o".to_string());
        assert_eq!(
            default_store_roots(home, &env).ollama.unwrap(),
            Path::new("/o")
        );
    }

    #[test]
    fn unknown_file_types_have_no_quant() {
        assert_eq!(quant_from_file_type(Some(15)).unwrap().as_str(), "Q4_K_M");
        assert!(quant_from_file_type(Some(999)).is_none());
        assert!(quant_from_file_type(None).is_none());
    }
}
