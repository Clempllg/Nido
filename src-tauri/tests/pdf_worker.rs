use std::{
    io::Write,
    process::{Command, Stdio},
};

use nido_core::chats::DocumentSection;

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
