//! PDF parsing runs in a separate process so a stalled parser can be terminated.

use std::{
    io::{self, Read, Write},
    path::PathBuf,
    process::{ExitCode, Stdio},
    sync::OnceLock,
    time::Duration,
};

use lopdf::{Document, LoadOptions};
use serde::{Deserialize, Serialize};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
    sync::Semaphore,
    time::timeout,
};

use super::documents::{
    too_large, unreadable, DocumentSection, MAX_FILE_BYTES, MAX_PAGES, MAX_TEXT_BYTES,
};
use crate::error::AppError;

const WORKER_ARG: &str = "--nido-pdf-worker";
const DEADLINE: Duration = Duration::from_secs(10);
const MAX_DECOMPRESSED_BYTES: usize = 16 * 1024 * 1024;
// JSON may expand text bytes up to sixfold, plus one object envelope per page.
const MAX_REPLY_BYTES: usize = MAX_TEXT_BYTES * 6 + MAX_PAGES * 32 + 64;

static WORKER: OnceLock<PathBuf> = OnceLock::new();
static WORKER_SLOTS: Semaphore = Semaphore::const_new(2);

/// Call before initializing the desktop app. Returns an exit status in the private worker
/// subprocess. A normal invocation records its executable as the PDF worker for this process.
pub fn initialize_pdf_worker() -> Option<ExitCode> {
    if std::env::args_os().nth(1).as_deref() == Some(WORKER_ARG.as_ref()) {
        return Some(match serve(io::stdin().lock(), io::stdout().lock()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::FAILURE,
        });
    }
    if let Ok(executable) = std::env::current_exe() {
        let _ = WORKER.set(executable);
    }
    None
}

#[derive(Deserialize, Serialize)]
enum Reply {
    Text(Vec<DocumentSection>),
    TooLarge,
    Unreadable,
}

impl Reply {
    fn into_result(self) -> Result<Vec<DocumentSection>, AppError> {
        match self {
            Self::Text(sections) => Ok(sections),
            Self::TooLarge => Err(too_large()),
            Self::Unreadable => Err(unreadable()),
        }
    }
}

fn serve(input: impl Read, mut output: impl Write) -> io::Result<()> {
    let mut bytes = Vec::new();
    input
        .take((MAX_FILE_BYTES + 1) as u64)
        .read_to_end(&mut bytes)?;
    let reply = extract(&bytes);
    serde_json::to_writer(&mut output, &reply)?;
    output.flush()
}

fn extract(bytes: &[u8]) -> Reply {
    if bytes.len() > MAX_FILE_BYTES {
        return Reply::TooLarge;
    }
    let options = LoadOptions::with_max_decompressed_size(MAX_DECOMPRESSED_BYTES);
    let Ok(document) = Document::load_mem_with_options(bytes, options) else {
        return Reply::Unreadable;
    };
    if document.page_iter().take(MAX_PAGES + 1).count() > MAX_PAGES {
        return Reply::TooLarge;
    }

    let mut sections = Vec::new();
    let mut text_bytes = 0;
    for page in document.get_pages().into_keys() {
        let Ok(text) = document.extract_text_with_limit(&[page], MAX_DECOMPRESSED_BYTES) else {
            return Reply::Unreadable;
        };
        if text.trim().is_empty() {
            continue;
        }
        if text.contains('\0') {
            return Reply::Unreadable;
        }
        text_bytes += text.len();
        if text_bytes > MAX_TEXT_BYTES {
            return Reply::TooLarge;
        }
        sections.push(DocumentSection {
            page: Some(page),
            text,
        });
    }
    if sections.is_empty() {
        return Reply::Unreadable;
    }
    Reply::Text(sections)
}

pub(super) async fn read(bytes: Vec<u8>) -> Result<Vec<DocumentSection>, AppError> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(too_large());
    }
    let executable = WORKER.get().ok_or_else(unreadable)?;
    let reply = timeout(DEADLINE, async {
        let _slot = WORKER_SLOTS.acquire().await.map_err(io::Error::other)?;
        let mut command = Command::new(executable);
        #[cfg(windows)]
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        command
            .arg(WORKER_ARG)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        run(command, &bytes).await
    })
    .await
    .map_err(|_| unreadable())?
    .map_err(|_| unreadable())?;
    reply.into_result()
}

async fn run(mut command: Command, bytes: &[u8]) -> io::Result<Reply> {
    let mut child = command.spawn()?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| io::Error::other("Missing worker stdin"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("Missing worker stdout"))?;
    let write = async move { stdin.write_all(bytes).await };
    let read = async move {
        let mut output = Vec::new();
        stdout
            .take((MAX_REPLY_BYTES + 1) as u64)
            .read_to_end(&mut output)
            .await?;
        if output.len() > MAX_REPLY_BYTES {
            return Err(io::Error::other("PDF worker exceeded output limit"));
        }
        Ok(output)
    };
    let (_, output, status) = tokio::try_join!(write, read, child.wait())?;
    if !status.success() {
        return Err(io::Error::other("PDF worker failed"));
    }
    Ok(serde_json::from_slice(&output)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorCode;

    #[test]
    fn text_keeps_its_page_number() {
        let sections = extract(include_bytes!("../../tests/fixtures/chat_document.pdf"))
            .into_result()
            .unwrap();
        assert_eq!(sections.len(), 1);
        assert_eq!(sections[0].page, Some(1));
        assert_eq!(sections[0].text.trim(), "A local lemon document.");
    }

    #[test]
    fn rejects_a_pdf_over_the_page_limit() {
        let error = extract(include_bytes!(
            "../../tests/fixtures/chat_document_over_page_limit.pdf"
        ))
        .into_result()
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::DocumentTooLarge);
    }

    #[test]
    fn a_scanned_pdf_has_no_readable_text() {
        let error = extract(include_bytes!(
            "../../tests/fixtures/chat_document_scanned.pdf"
        ))
        .into_result()
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::DocumentUnreadable);
    }

    #[test]
    fn a_corrupt_pdf_has_no_readable_text() {
        let error = extract(include_bytes!(
            "../../tests/fixtures/chat_document_corrupted.pdf"
        ))
        .into_result()
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::DocumentUnreadable);
    }

    #[test]
    fn rejects_a_pdf_over_the_input_size_limit() {
        let error = extract(&vec![0; MAX_FILE_BYTES + 1])
            .into_result()
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::DocumentTooLarge);
    }
}
