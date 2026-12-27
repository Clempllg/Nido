use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

use nido_core::chats::{read_pdf_with_worker, DocumentSection};

#[path = "../../crates/nido-core/tests/support/object_streams.rs"]
mod object_streams;

#[test]
fn desktop_binary_extracts_pdf_text_in_worker_mode() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_nido-app"))
        .arg("--nido-pdf-worker")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(include_bytes!(
            "../../crates/nido-core/tests/fixtures/chat_document.pdf"
        ))
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let sections: Vec<DocumentSection> = serde_json::from_value(json["Text"].clone()).unwrap();
    assert_eq!(sections.len(), 1);
    assert_eq!(sections[0].page, Some(1));
    assert_eq!(sections[0].text.trim(), "A local lemon document.");
}

/// Runs the real parser on a small file that expands to well over 100 MiB of parsed objects.
#[tokio::test]
async fn desktop_binary_is_stopped_when_a_pdf_expands_past_the_memory_limit() {
    const MIB: usize = 1024 * 1024;
    let executable = Path::new(env!("CARGO_BIN_EXE_nido-app"));
    let bytes = object_streams::pdf_with_object_streams(10, 16 * MIB - 64);
    assert!(bytes.len() < MIB);

    // With room to spare the file is read, so the limit is what rejects it below.
    let sections = read_pdf_with_worker(executable, 2048 * MIB as u64, &bytes)
        .await
        .unwrap();
    assert_eq!(sections[0].text.trim(), "Normal");

    let error = read_pdf_with_worker(executable, 64 * MIB as u64, &bytes)
        .await
        .unwrap_err();
    assert_eq!(error.code, nido_core::error::ErrorCode::DocumentUnreadable);
}
