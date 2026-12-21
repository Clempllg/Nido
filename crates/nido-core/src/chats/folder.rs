//! A local folder attached to a chat as extra context.
//!
//! The folder is read again before each generation: files are found by a bounded walk, their
//! text is extracted locally and cached by path, size and
//! modification time, so only new or changed files are read again. Nothing is copied out of the
//! folder and the chat only ever runs on Nido's local runtime.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use tokio::io::AsyncReadExt;
use ts_rs::TS;

use super::documents::{ChatDocument, DocumentSection, MAX_FILE_BYTES, MAX_TEXT_BYTES};
use super::pdf;
use crate::error::{AppError, ErrorCode};

/// Most files read from one folder; further files are counted as skipped.
pub(crate) const MAX_FOLDER_FILES: usize = 200;
/// Deepest directory level visited below the folder itself.
const MAX_DEPTH: usize = 8;
/// Most directory entries looked at, so a huge tree cannot stall a generation.
const MAX_ENTRIES: usize = 20_000;
/// Directories that hold dependencies or build output rather than the user's material.
const IGNORED_DIRS: &[&str] = &[
    "node_modules",
    "target",
    "build",
    "dist",
    "__pycache__",
    "venv",
];
/// Text formats read as UTF-8.
const TEXT_EXTENSIONS: &[&str] = &["txt", "md", "markdown", "csv", "tsv", "json", "log"];

/// What Nido read from a chat's folder, shown next to the composer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct FolderSummary {
    /// Absolute path of the folder.
    pub path: String,
    /// Folder name shown to the user.
    pub name: String,
    /// Files whose text is available to the model.
    pub files: u32,
    /// Supported files left out (too large, unreadable, over the file limit).
    pub skipped: u32,
}

/// Extracted text of one file, valid while its size and modification time are unchanged.
#[derive(Clone)]
struct CachedFile {
    size: u64,
    modified: Option<SystemTime>,
    sections: Option<Vec<DocumentSection>>,
}

/// Extraction cache shared by all chats, keyed by absolute file path.
#[derive(Default)]
pub(crate) struct FolderCache(Mutex<HashMap<PathBuf, CachedFile>>);

/// A file found by the walk.
struct Candidate {
    absolute: PathBuf,
    relative: String,
    size: u64,
    modified: Option<SystemTime>,
}

pub(crate) fn unavailable() -> AppError {
    AppError::new(
        ErrorCode::FolderUnavailable,
        "The chat folder is no longer available",
    )
}

/// Checks that `path` is an absolute path to an existing folder.
pub(crate) fn validate_path(path: &str) -> Result<PathBuf, AppError> {
    let path = PathBuf::from(path);
    if !path.is_absolute() {
        return Err(AppError::new(
            ErrorCode::InvalidInput,
            "The folder must be an absolute path",
        ));
    }
    if !path.is_dir() {
        return Err(unavailable());
    }
    Ok(path)
}

fn extension(name: &str) -> Option<String> {
    name.rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
}

fn is_supported(name: &str) -> bool {
    extension(name).is_some_and(|ext| ext == "pdf" || TEXT_EXTENSIONS.contains(&ext.as_str()))
}

/// Walks the folder without following symbolic links. Returns the files to read, sorted by
/// path, and the number of supported files left out.
fn walk(root: &Path) -> Result<(Vec<Candidate>, u32), AppError> {
    let mut found = Vec::new();
    let mut skipped = 0u32;
    let mut entries_seen = 0usize;
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    let mut first = true;
    while let Some((dir, depth)) = stack.pop() {
        let entries = match std::fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(_) if first => return Err(unavailable()),
            Err(_) => continue,
        };
        first = false;
        for entry in entries.flatten() {
            entries_seen += 1;
            if entries_seen > MAX_ENTRIES {
                return Ok((found, skipped));
            }
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if name.starts_with('.') {
                continue;
            }
            // `file_type` does not follow symbolic links, so links are never visited.
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() {
                if depth < MAX_DEPTH && !IGNORED_DIRS.contains(&name) {
                    stack.push((path, depth + 1));
                }
            } else if kind.is_file() && is_supported(name) {
                let Ok(meta) = entry.metadata() else {
                    skipped += 1;
                    continue;
                };
                if meta.len() == 0 || meta.len() > MAX_FILE_BYTES as u64 {
                    skipped += 1;
                    continue;
                }
                let Ok(relative) = path.strip_prefix(root) else {
                    continue;
                };
                found.push(Candidate {
                    relative: relative.to_string_lossy().into_owned(),
                    absolute: path,
                    size: meta.len(),
                    modified: meta.modified().ok(),
                });
            }
        }
    }
    found.sort_by(|a, b| a.relative.cmp(&b.relative));
    if found.len() > MAX_FOLDER_FILES {
        skipped += u32::try_from(found.len() - MAX_FOLDER_FILES).unwrap_or(u32::MAX);
        found.truncate(MAX_FOLDER_FILES);
    }
    Ok((found, skipped))
}

/// Keeps at most `MAX_TEXT_BYTES` of text, cut on a character boundary.
fn truncate(mut text: String) -> String {
    if text.len() > MAX_TEXT_BYTES {
        let mut end = MAX_TEXT_BYTES;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
    }
    text
}

/// Extracts the text of one file; `None` when it has no readable text.
async fn extract(candidate: &Candidate) -> Option<Vec<DocumentSection>> {
    let mut bytes = Vec::new();
    tokio::fs::File::open(&candidate.absolute)
        .await
        .ok()?
        .take((MAX_FILE_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .await
        .ok()?;
    if bytes.len() > MAX_FILE_BYTES {
        return None;
    }
    let sections = if extension(&candidate.relative).as_deref() == Some("pdf") {
        pdf::read(bytes).await.ok()?
    } else {
        let text = String::from_utf8(bytes).ok()?;
        vec![DocumentSection {
            page: None,
            text: truncate(text.trim_start_matches('\u{feff}').to_string()),
        }]
    };
    let mut budget = MAX_TEXT_BYTES;
    let sections: Vec<DocumentSection> = sections
        .into_iter()
        .filter(|s| !s.text.trim().is_empty() && !s.text.contains('\0'))
        .take_while(|s| {
            let fits = s.text.len() <= budget;
            budget = budget.saturating_sub(s.text.len());
            fits
        })
        .collect();
    (!sections.is_empty()).then_some(sections)
}

impl FolderCache {
    /// Reads the folder at `path`: the documents available to the model (named by their path
    /// inside the folder) and a summary for the user.
    pub(crate) async fn read(
        &self,
        path: &str,
    ) -> Result<(Vec<ChatDocument>, FolderSummary), AppError> {
        let root = validate_path(path)?;
        let walk_root = root.clone();
        let (candidates, mut skipped) = tokio::task::spawn_blocking(move || walk(&walk_root))
            .await
            .map_err(|_| unavailable())??;
        let mut documents = Vec::new();
        for candidate in &candidates {
            let cached = self
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .get(&candidate.absolute)
                .filter(|c| c.size == candidate.size && c.modified == candidate.modified)
                .cloned();
            let sections = match cached {
                Some(c) => c.sections,
                None => {
                    let sections = extract(candidate).await;
                    self.0
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .insert(
                            candidate.absolute.clone(),
                            CachedFile {
                                size: candidate.size,
                                modified: candidate.modified,
                                sections: sections.clone(),
                            },
                        );
                    sections
                }
            };
            match sections {
                Some(sections) => documents.push(ChatDocument {
                    name: candidate.relative.clone(),
                    sections,
                }),
                None => skipped += 1,
            }
        }
        let name = root
            .file_name()
            .map_or_else(|| path.to_string(), |n| n.to_string_lossy().into_owned());
        let summary = FolderSummary {
            path: path.to_string(),
            name,
            files: u32::try_from(documents.len()).unwrap_or(u32::MAX),
            skipped,
        };
        Ok((documents, summary))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, relative: &str, content: &[u8]) {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }

    #[tokio::test]
    async fn reads_supported_files_and_skips_hidden_ignored_and_binary_ones() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(root, "notes.md", b"# Notes\nThe pump needs oil.");
        write(root, "sub/data.csv", b"a,b\n1,2");
        write(root, ".hidden/secret.md", b"secret");
        write(root, ".env.txt", b"secret");
        write(root, "node_modules/pkg/readme.md", b"dependency");
        write(root, "image.png", b"\x89PNG");
        write(root, "broken.txt", b"\xff\xfe\xfd");
        write(root, "empty.txt", b"");

        let cache = FolderCache::default();
        let (docs, summary) = cache.read(root.to_str().unwrap()).await.unwrap();
        let names: Vec<_> = docs.iter().map(|d| Path::new(&d.name)).collect();
        assert_eq!(names, [Path::new("notes.md"), Path::new("sub/data.csv")]);
        assert_eq!(summary.files, 2);
        // The unreadable and the empty text files are reported, not silently dropped.
        assert_eq!(summary.skipped, 2);
        assert_eq!(
            summary.name,
            root.file_name().unwrap().to_string_lossy().as_ref()
        );
    }

    #[tokio::test]
    async fn caps_the_number_of_files() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..MAX_FOLDER_FILES + 3 {
            write(dir.path(), &format!("f{i:04}.txt"), b"text");
        }
        let (docs, summary) = FolderCache::default()
            .read(dir.path().to_str().unwrap())
            .await
            .unwrap();
        assert_eq!(docs.len(), MAX_FOLDER_FILES);
        assert_eq!(summary.skipped, 3);
    }

    #[tokio::test]
    async fn changed_files_are_read_again() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "a.txt", b"first");
        let cache = FolderCache::default();
        let path = dir.path().to_str().unwrap();
        let (docs, _) = cache.read(path).await.unwrap();
        assert_eq!(docs[0].sections[0].text, "first");
        write(dir.path(), "a.txt", b"second version");
        let (docs, _) = cache.read(path).await.unwrap();
        assert_eq!(docs[0].sections[0].text, "second version");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn symbolic_links_are_not_followed() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        write(outside.path(), "private.txt", b"outside");
        std::os::unix::fs::symlink(outside.path(), dir.path().join("link")).unwrap();
        std::os::unix::fs::symlink(
            outside.path().join("private.txt"),
            dir.path().join("file.txt"),
        )
        .unwrap();
        let (docs, _) = FolderCache::default()
            .read(dir.path().to_str().unwrap())
            .await
            .unwrap();
        assert!(docs.is_empty());
    }

    #[tokio::test]
    async fn missing_or_relative_folders_are_rejected() {
        let cache = FolderCache::default();
        assert_eq!(
            cache.read("relative/dir").await.unwrap_err().code,
            ErrorCode::InvalidInput
        );
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing");
        assert_eq!(
            cache
                .read(missing.to_str().unwrap())
                .await
                .unwrap_err()
                .code,
            ErrorCode::FolderUnavailable
        );
    }
}
