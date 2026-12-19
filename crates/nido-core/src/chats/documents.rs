//! Local document ingestion and bounded prompt context.

use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::Message;
use crate::error::{AppError, ErrorCode};

pub(super) const MAX_FILE_BYTES: usize = 10 * 1024 * 1024;
const MAX_DOCUMENTS: usize = 4;
const MAX_PAGES: usize = 250;
pub(super) const MAX_TEXT_BYTES: usize = 256 * 1024;
const CONTEXT_BYTES: usize = 4800;
const CONTEXT_DOCUMENTS: usize = 16;
const PASSAGE_BYTES: usize = 950;

/// Extracted document retained with a user message.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ChatDocument {
    /// Base filename shown in citations.
    pub name: String,
    /// Text sections in document order.
    pub sections: Vec<DocumentSection>,
}

/// A section of extracted text, with a page number when applicable.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DocumentSection {
    /// One-based PDF page index.
    pub page: Option<u32>,
    /// Extracted text.
    pub text: String,
}

fn document_error(code: ErrorCode, message: &str) -> AppError {
    AppError::new(code, message)
}

fn unreadable() -> AppError {
    document_error(ErrorCode::DocumentUnreadable, "No readable document text")
}

fn too_large() -> AppError {
    document_error(
        ErrorCode::DocumentTooLarge,
        "Document exceeds the extraction limit",
    )
}

/// A provider must never receive a conversation containing document data or its answers.
pub fn local_documents_only() -> AppError {
    document_error(
        ErrorCode::DocumentsLocalOnly,
        "Document chats require a Nido model",
    )
}

/// Extracts text from a local document sent by the composer. PDF extraction uses macOS PDFKit.
pub async fn read_document(name: String, data: String) -> Result<ChatDocument, AppError> {
    if data.len() > MAX_FILE_BYTES.div_ceil(3) * 4 {
        return Err(too_large());
    }
    let bytes = STANDARD.decode(data).map_err(|_| unreadable())?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err(too_large());
    }
    let name = std::path::Path::new(&name)
        .file_name()
        .and_then(|part| part.to_str())
        .filter(|part| !part.is_empty() && part.len() <= 255 && !part.contains(char::is_control))
        .ok_or_else(unreadable)?
        .to_string();
    let extension = name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase());
    let sections = match extension.as_deref() {
        Some("pdf") => read_pdf(bytes).await?,
        Some("txt" | "md" | "csv" | "json" | "log" | "tsv") => vec![DocumentSection {
            page: None,
            text: String::from_utf8(bytes)
                .map_err(|_| unreadable())?
                .trim_start_matches('\u{feff}')
                .to_string(),
        }],
        _ => return Err(unreadable()),
    };
    let document = ChatDocument { name, sections };
    validate(std::slice::from_ref(&document))?;
    Ok(document)
}

pub(super) fn validate(documents: &[ChatDocument]) -> Result<(), AppError> {
    if documents.len() > MAX_DOCUMENTS {
        return Err(too_large());
    }
    for document in documents {
        if document.sections.len() > MAX_PAGES
            || document
                .sections
                .iter()
                .map(|section| section.text.len())
                .sum::<usize>()
                > MAX_TEXT_BYTES
        {
            return Err(too_large());
        }
        if document.name.is_empty()
            || document.name.len() > 255
            || document.name.contains(['/', '\\'])
            || document.name.contains(char::is_control)
            || !document
                .sections
                .iter()
                .any(|section| !section.text.trim().is_empty() && !section.text.contains('\0'))
            || document.sections.iter().any(|section| {
                section.text.contains('\0')
                    || section
                        .page
                        .is_some_and(|page| page == 0 || page > MAX_PAGES as u32)
            })
        {
            return Err(unreadable());
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
pub(super) async fn read_pdf(bytes: Vec<u8>) -> Result<Vec<DocumentSection>, AppError> {
    use std::process::Stdio;
    use tokio::{io::AsyncWriteExt, process::Command, time::timeout};

    // Pass the document as data on stdin. The script is static and runs without shell evaluation.
    let mut child = Command::new("/usr/bin/osascript")
        .args(["-l", "JavaScript", "-e", include_str!("pdfkit.js")])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| unreadable())?;
    let mut stdin = child.stdin.take().ok_or_else(unreadable)?;
    let output = timeout(std::time::Duration::from_secs(10), async move {
        stdin.write_all(&bytes).await?;
        drop(stdin);
        child.wait_with_output().await
    })
    .await
    .map_err(|_| unreadable())?
    .map_err(|_| unreadable())?;
    if !output.status.success() {
        return Err(unreadable());
    }
    if output.stdout == b"null\n" {
        return Err(too_large());
    }
    serde_json::from_slice(&output.stdout).map_err(|_| unreadable())
}

#[cfg(not(target_os = "macos"))]
pub(super) async fn read_pdf(_bytes: Vec<u8>) -> Result<Vec<DocumentSection>, AppError> {
    Err(unreadable())
}

fn passages(mut text: &str) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || {
        if text.is_empty() {
            return None;
        }
        let mut end = text.len().min(PASSAGE_BYTES);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        if end < text.len() {
            if let Some((index, _)) = text[..end]
                .char_indices()
                .rfind(|(index, ch)| *index >= PASSAGE_BYTES / 2 && ch.is_whitespace())
            {
                end = index;
            }
        }
        let (passage, rest) = text.split_at(end);
        text = rest.trim_start();
        Some(passage.trim())
    })
}

/// Passages for the latest user request: from documents attached to the conversation and from
/// `folder` (a chat's folder). Attached documents may fill the budget with any passage; folder
/// files, which can be many, only contribute passages that share a word with the request
/// (their path counts too).
pub(super) fn excerpts(
    history: &[Message],
    pending: Option<&Message>,
    folder: &[ChatDocument],
) -> Vec<ChatDocument> {
    use std::collections::HashSet;
    let attached: Vec<&ChatDocument> = pending
        .into_iter()
        .chain(history.iter().rev())
        .filter(|message| message.role == super::MessageRole::User)
        .flat_map(|message| message.documents.iter().flatten())
        .take(CONTEXT_DOCUMENTS)
        .collect();
    if attached.is_empty() && folder.is_empty() {
        return Vec::new();
    }
    let Some(query) = pending.or_else(|| {
        history
            .iter()
            .rfind(|message| message.role == super::MessageRole::User)
    }) else {
        return Vec::new();
    };
    let words = query
        .content
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|word| word.chars().count() > 2)
        .map(str::to_lowercase)
        .collect::<HashSet<_>>();
    let matches = |text: &str| {
        text.split(|ch: char| !ch.is_alphanumeric())
            .map(str::to_lowercase)
            .filter(|word| words.contains(word))
            .collect::<HashSet<_>>()
    };
    let mut candidates = Vec::new();
    for document in &attached {
        for section in &document.sections {
            for passage in passages(section.text.trim()) {
                let score = matches(passage).len();
                candidates.push((score, document.name.as_str(), section.page, passage));
            }
        }
    }
    for document in folder {
        let name_words = matches(&document.name);
        for section in &document.sections {
            for passage in passages(section.text.trim()) {
                let mut found = matches(passage);
                found.extend(name_words.iter().cloned());
                if !found.is_empty() {
                    candidates.push((found.len(), document.name.as_str(), section.page, passage));
                }
            }
        }
    }
    candidates.sort_by_key(|candidate| std::cmp::Reverse(candidate.0));
    let mut excerpts = Vec::new();
    let mut total_bytes = 0;
    for (_, name, page, passage) in candidates {
        let length = source_label(name, page).len() + passage.len() + 3;
        if total_bytes + length > CONTEXT_BYTES {
            continue;
        }
        total_bytes += length;
        excerpts.push(ChatDocument {
            name: name.into(),
            sections: vec![DocumentSection {
                page,
                text: passage.into(),
            }],
        });
    }
    excerpts
}

pub(super) fn source_label(name: &str, page: Option<u32>) -> String {
    match page {
        Some(page) => format!("[{name}, p. {page}]"),
        None => format!("[{name}]"),
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn extracts_pdf_text_with_its_page_number() {
        let data = STANDARD.encode(include_bytes!("../../tests/fixtures/chat_document.pdf"));
        let document = read_document("reference.pdf".into(), data).await.unwrap();
        assert_eq!(document.name, "reference.pdf");
        assert_eq!(document.sections.len(), 1);
        assert_eq!(document.sections[0].page, Some(1));
        assert_eq!(document.sections[0].text.trim(), "A local lemon document.");
    }
}
