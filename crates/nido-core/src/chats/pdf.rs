//! PDF parsing runs in a separate process so a stalled parser can be terminated.

use std::{
    io::{self, Read, Write},
    path::{Path, PathBuf},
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
// Bounds the decompressed size of any one stream while loading, and of one page's content while
// extracting its text. A real page of text is far below this.
const MAX_STREAM_BYTES: usize = 4 * 1024 * 1024;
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
    let options = LoadOptions::with_max_decompressed_size(MAX_STREAM_BYTES);
    let Ok(document) = Document::load_mem_with_options(bytes, options) else {
        return Reply::Unreadable;
    };
    if document.page_iter().take(MAX_PAGES + 1).count() > MAX_PAGES {
        return Reply::TooLarge;
    }

    // Residual risk: without `unsafe` there is no portable way to cap this process's memory
    // (no `setrlimit`). The limits above and below bound each stream and each page, and the
    // running text total stops the work early, but a hostile file can still make the worker use
    // a few times `MAX_STREAM_BYTES` before the parent's deadline kills it. The worker is a
    // separate process, so the app itself is not affected.
    let mut sections = Vec::new();
    let mut text_bytes = 0;
    for page in document.get_pages().into_keys() {
        // The limit is per page, not the remaining text budget: content streams carry far more
        // operator bytes than text, so a budget-sized limit would reject ordinary pages.
        let Ok(text) = document.extract_text_with_limit(&[page], MAX_STREAM_BYTES) else {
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
    let Some(executable) = WORKER.get() else {
        tracing::error!("PDF worker is not initialised; call initialize_pdf_worker at startup");
        return Err(unreadable());
    };
    read_with(executable, &WORKER_SLOTS, DEADLINE, &bytes).await
}

/// Waits for a free slot, then runs one worker. Only the worker run is bounded by `deadline`:
/// time spent queued behind other PDFs must not count against it.
async fn read_with(
    executable: &Path,
    slots: &Semaphore,
    deadline: Duration,
    bytes: &[u8],
) -> Result<Vec<DocumentSection>, AppError> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(too_large());
    }
    let Ok(_slot) = slots.acquire().await else {
        tracing::error!("PDF worker slots are closed");
        return Err(unreadable());
    };
    let mut command = Command::new(executable);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    command
        .arg(WORKER_ARG)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    // Dropping the future on timeout drops the child, and `kill_on_drop` terminates it.
    let reply = match timeout(deadline, run(command, bytes)).await {
        Ok(Ok(reply)) => reply,
        Ok(Err(error)) => {
            tracing::warn!(%error, "PDF worker failed");
            return Err(unreadable());
        }
        Err(_) => {
            tracing::warn!(?deadline, "PDF worker timed out");
            return Err(unreadable());
        }
    };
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

    #[cfg(unix)]
    fn stub_worker(dir: &Path, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join("worker.sh");
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn waiting_for_a_slot_does_not_count_against_the_deadline() {
        let dir = tempfile::tempdir().unwrap();
        let worker = stub_worker(dir.path(), "cat >/dev/null; echo '\"TooLarge\"'");
        let slots = std::sync::Arc::new(Semaphore::new(1));
        let held = slots.clone().acquire_owned().await.unwrap();
        let release = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(600)).await;
            drop(held);
        });
        // The queue wait (600 ms) is longer than the deadline (400 ms) but the worker is fast.
        let error = read_with(&worker, &slots, Duration::from_millis(400), b"%PDF")
            .await
            .unwrap_err();
        release.await.unwrap();
        assert_eq!(error.code, ErrorCode::DocumentTooLarge);
    }
}
