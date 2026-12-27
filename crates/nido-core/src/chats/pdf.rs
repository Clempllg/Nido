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
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
    sync::Semaphore,
    time::{interval, timeout, MissedTickBehavior},
};

use super::documents::{
    too_large, unreadable, DocumentSection, MAX_FILE_BYTES, MAX_PAGES, MAX_TEXT_BYTES,
};
use crate::error::AppError;

const WORKER_ARG: &str = "--nido-pdf-worker";
const DEADLINE: Duration = Duration::from_secs(10);
// Bounds the decompressed size of any one stream while loading, and of one page's content while
// extracting its text. Vector drawing operators and object streams count towards it too, so it
// is well above what the text alone needs.
const MAX_STREAM_BYTES: usize = 16 * 1024 * 1024;
// JSON may expand text bytes up to sixfold, plus one object envelope per page.
const MAX_REPLY_BYTES: usize = MAX_TEXT_BYTES * 6 + MAX_PAGES * 32 + 64;

// Bounds the worker's resident memory as a whole. Parsed content takes far more room than its
// bytes: one page of 16 MiB of drawing operators needs about 1.6 GiB, and ten such pages about
// 2.7 GiB, so a lower limit would reject documents that the limits above accept.
const MAX_WORKER_BYTES: u64 = 3 * 1024 * 1024 * 1024;
// How often the parent reads the worker's memory. One read costs a few tens of microseconds.
const MEMORY_POLL: Duration = Duration::from_millis(25);

static WORKER: OnceLock<PathBuf> = OnceLock::new();
static WORKER_SLOTS: Semaphore = Semaphore::const_new(2);

/// Call before initializing the desktop app. Returns an exit status in the private worker
/// subprocess. A normal invocation records its executable as the PDF worker for this process.
///
/// Any process started with `--nido-pdf-worker` as its first argument enters worker mode: it
/// reads a document from stdin, writes the extracted text to stdout and exits, without opening a
/// window or touching user data. That is harmless: the mode exposes nothing the app does not
/// already do for a document the user picked, and a user who can launch the binary with
/// arguments can already run the app itself.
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
    Unreadable(Unreadable),
}

/// Why a document has no text. Only used for diagnostics; the user always sees the same error.
#[derive(Debug, Deserialize, Serialize)]
enum Unreadable {
    Parse,
    Encrypted,
    PageText,
    NoText,
}

impl Reply {
    fn into_result(self) -> Result<Vec<DocumentSection>, AppError> {
        match self {
            Self::Text(sections) => Ok(sections),
            Self::TooLarge => Err(too_large()),
            Self::Unreadable(reason) => {
                tracing::info!(?reason, "PDF has no readable text");
                Err(unreadable())
            }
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
        return Reply::Unreadable(Unreadable::Parse);
    };
    if document.is_encrypted() {
        return Reply::Unreadable(Unreadable::Encrypted);
    }
    if document.page_iter().take(MAX_PAGES + 1).count() > MAX_PAGES {
        return Reply::TooLarge;
    }

    // `MAX_STREAM_BYTES` applies to each stream and each page separately, while loading keeps
    // the parsed objects of every object stream. The total is bounded by the parent, which
    // kills this process once its resident memory passes `MAX_WORKER_BYTES`.
    //
    // Residual risk: without `unsafe` there is no portable way to make the system enforce that
    // bound (no `setrlimit`). The parent only polls, so the worker can overshoot by what it
    // allocates between two reads, typically a few hundred MiB, or more if the parent is not
    // scheduled. Resident memory also leaves out pages the system has compressed or swapped, so
    // on a machine already short of memory the worker can hold more than the limit; the
    // deadline still applies. Each of the two slots has its own limit.
    let mut sections = Vec::new();
    let mut text_bytes = 0;
    for page in document.get_pages().into_keys() {
        // The limit is per page, not the remaining text budget: content streams carry far more
        // operator bytes than text, so a budget-sized limit would reject ordinary pages.
        let Ok(text) = document.extract_text_with_limit(&[page], MAX_STREAM_BYTES) else {
            return Reply::Unreadable(Unreadable::PageText);
        };
        // Whitespace, NUL and U+FFFD (a failed decode) carry no text on their own.
        if text
            .chars()
            .all(|c| c.is_whitespace() || matches!(c, '\0' | '\u{fffd}'))
        {
            continue;
        }
        // `validate` rejects a section containing NUL. Mark it as undecodable rather than drop
        // it, which would join its neighbours ("1?5" must not read as "15").
        let text = text.replace('\0', "\u{fffd}");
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
        return Reply::Unreadable(Unreadable::NoText);
    }
    Reply::Text(sections)
}

pub(super) async fn read(bytes: Vec<u8>) -> Result<Vec<DocumentSection>, AppError> {
    let Some(executable) = WORKER.get() else {
        // A programming error in the host application, not a problem with the document.
        tracing::error!("PDF worker is not initialised; call initialize_pdf_worker at startup");
        return Err(unreadable());
    };
    read_with(
        executable,
        &WORKER_SLOTS,
        DEADLINE,
        MAX_WORKER_BYTES,
        &bytes,
    )
    .await
}

/// Waits for a free slot, then runs one worker. Only the worker run is bounded by `deadline`:
/// time spent queued behind other PDFs must not count against it. The worker is killed once its
/// resident memory exceeds `memory_cap` bytes.
async fn read_with(
    executable: &Path,
    slots: &Semaphore,
    deadline: Duration,
    memory_cap: u64,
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
    let reply = match timeout(deadline, run(command, bytes, memory_cap)).await {
        Ok(Ok(reply)) => reply,
        Ok(Err(error)) => {
            // Spawn failure, crash or non-zero exit, too much memory, oversized reply or
            // malformed reply.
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

/// Resident memory of the process `pid`, or `None` if it cannot be read.
fn resident_bytes(system: &mut System, pid: u32) -> Option<u64> {
    let pid = Pid::from_u32(pid);
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        true,
        ProcessRefreshKind::nothing().with_memory().without_tasks(),
    );
    system.process(pid).map(|process| process.memory())
}

async fn run(mut command: Command, bytes: &[u8], memory_cap: u64) -> io::Result<Reply> {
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
    let exchange = async { tokio::try_join!(write, read) };
    tokio::pin!(exchange);
    // Without a reading of its memory, the worker is still bounded by the deadline.
    let mut system = System::new().ok();
    let mut poll = interval(MEMORY_POLL);
    poll.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut output = None;
    let mut status = None;
    let (output, status) = loop {
        tokio::select! {
            done = &mut exchange, if output.is_none() => output = Some(done?.1),
            done = child.wait(), if status.is_none() => status = Some(done?),
            _ = poll.tick() => {
                // `id` is `None` once the child is reaped, so a reused pid is never read.
                let resident = child
                    .id()
                    .zip(system.as_mut())
                    .and_then(|(pid, system)| resident_bytes(system, pid));
                if let Some(resident) = resident.filter(|&resident| resident > memory_cap) {
                    // Kills and reaps.
                    child.kill().await?;
                    return Err(io::Error::other(format!(
                        "PDF worker used {resident} bytes of memory, over the {memory_cap} limit"
                    )));
                }
            }
        }
        if let (Some(_), Some(status)) = (&output, status) {
            break (output.take().unwrap_or_default(), status);
        }
    };
    if !status.success() {
        return Err(io::Error::other(format!("PDF worker exited with {status}")));
    }
    Ok(serde_json::from_slice(&output)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorCode;

    /// A memory limit far above what any stub worker uses.
    #[cfg(unix)]
    const CAP: u64 = MAX_WORKER_BYTES;

    /// Builds a one-font PDF with one page per content stream.
    fn build_pdf(contents: &[&str]) -> Vec<u8> {
        use lopdf::dictionary;
        build_pdf_with_font(contents, |doc| {
            doc.add_object(dictionary! {
                "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
            })
        })
    }

    /// Like [`build_pdf`], with the font (named `F1`) created by `font`.
    fn build_pdf_with_font(
        contents: &[&str],
        font: impl FnOnce(&mut Document) -> lopdf::ObjectId,
    ) -> Vec<u8> {
        use lopdf::{dictionary, Object, Stream};
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let font_id = font(&mut doc);
        let resources = dictionary! { "Font" => dictionary! { "F1" => font_id } };
        let mut kids = Vec::new();
        for content in contents {
            let content_id =
                doc.add_object(Stream::new(dictionary! {}, content.as_bytes().to_vec()));
            let page_id = doc.add_object(dictionary! {
                "Type" => "Page", "Parent" => pages_id, "Contents" => content_id,
                "MediaBox" => vec![0.into(), 0.into(), 300.into(), 300.into()],
                "Resources" => resources.clone(),
            });
            kids.push(Object::Reference(page_id));
        }
        doc.objects.insert(
            pages_id,
            dictionary! {
                "Type" => "Pages", "Count" => kids.len() as i64, "Kids" => kids,
            }
            .into(),
        );
        let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", catalog_id);
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).unwrap();
        bytes
    }

    fn page_text(text: &str) -> String {
        format!("BT /F1 12 Tf 20 200 Td ({text}) Tj ET")
    }

    /// A Type0 / Identity-H font whose ToUnicode CMap maps code 1 to NUL, 2 to U+FFFD, 3 to "A",
    /// 4 to "fi" (a ligature glyph) and 5 to "é".
    fn to_unicode_font(doc: &mut Document) -> lopdf::ObjectId {
        use lopdf::{dictionary, Stream};
        let cmap = "/CIDInit /ProcSet findresource begin 12 dict begin begincmap\n\
            /CMapName /Test def /CMapType 2 def\n\
            1 begincodespacerange <0000> <FFFF> endcodespacerange\n\
            5 beginbfchar\n<0001> <0000>\n<0002> <FFFD>\n<0003> <0041>\n\
            <0004> <00660069>\n<0005> <00E9>\nendbfchar\n\
            endcmap CMapName currentdict /CMap defineresource pop end end";
        let to_unicode = doc.add_object(Stream::new(dictionary! {}, cmap.as_bytes().to_vec()));
        let descriptor = doc.add_object(dictionary! {
            "Type" => "FontDescriptor", "FontName" => "ABCDEF+Test", "Flags" => 4,
        });
        let descendant = doc.add_object(dictionary! {
            "Type" => "Font", "Subtype" => "CIDFontType2", "BaseFont" => "ABCDEF+Test",
            "CIDSystemInfo" => dictionary! {
                "Registry" => lopdf::Object::string_literal("Adobe"),
                "Ordering" => lopdf::Object::string_literal("Identity"),
                "Supplement" => 0,
            },
            "FontDescriptor" => descriptor,
        });
        doc.add_object(dictionary! {
            "Type" => "Font", "Subtype" => "Type0", "BaseFont" => "ABCDEF+Test",
            "Encoding" => "Identity-H", "DescendantFonts" => vec![descendant.into()],
            "ToUnicode" => to_unicode,
        })
    }

    #[test]
    fn to_unicode_text_keeps_a_mark_for_undecodable_characters() {
        let content = "BT /F1 12 Tf 20 200 Td <00030001000200040005> Tj ET";
        let bytes = build_pdf_with_font(&[content], to_unicode_font);
        let sections = extract(&bytes).into_result().unwrap();
        assert_eq!(sections.len(), 1);
        assert_eq!(sections[0].text.trim(), "A\u{fffd}\u{fffd}fi\u{e9}");
        // The result must be accepted by the validation applied to every document.
        super::super::documents::validate(&[super::super::documents::ChatDocument {
            name: "a.pdf".into(),
            sections,
        }])
        .unwrap();
    }

    #[test]
    fn a_page_of_only_nul_bytes_does_not_reject_the_document() {
        let kept = "BT /F1 12 Tf 20 200 Td <0003> Tj ET";
        let bad = "BT /F1 12 Tf 20 200 Td <00010002> Tj ET";
        let bytes = build_pdf_with_font(&[bad, kept], to_unicode_font);
        let sections = extract(&bytes).into_result().unwrap();
        assert_eq!(sections.len(), 1);
        assert_eq!(sections[0].page, Some(2));
        assert_eq!(sections[0].text.trim(), "A");
    }

    /// Deflates `raw` the way a real producer would.
    fn flate(raw: Vec<u8>) -> Vec<u8> {
        let mut stream = lopdf::Stream::new(lopdf::dictionary! {}, raw);
        stream.compress().unwrap();
        assert!(stream.dict.has(b"Filter"));
        stream.content
    }

    #[test]
    fn a_page_with_heavy_vector_graphics_does_not_reject_the_document() {
        // About 6 MiB of path operators, as in a detailed drawing or map.
        let drawing = "0 0 m 100 100 l S\n".repeat(6 * 1024 * 1024 / 18);
        let mut doc = Document::load_mem(&build_pdf(&[&page_text("Normal"), "BT ET"])).unwrap();
        let page = doc.page_iter().nth(1).unwrap();
        let content = doc.get_page_contents(page)[0];
        let stream = doc
            .get_object_mut(content)
            .unwrap()
            .as_stream_mut()
            .unwrap();
        stream.dict.set("Filter", "FlateDecode");
        stream.content = flate(drawing.into_bytes());
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).unwrap();
        let sections = extract(&bytes).into_result().unwrap();
        assert_eq!(sections.len(), 1);
        assert_eq!(sections[0].text.trim(), "Normal");
    }

    /// A one-page PDF with an object stream that inflates to a little over `filler` bytes and an
    /// XRef stream pointing into it. Assembled by hand: `Document::save_to` drops object streams.
    fn pdf_with_object_stream(filler: usize) -> Vec<u8> {
        fn object(out: &mut Vec<u8>, offsets: &mut Vec<usize>, body: &[u8]) {
            offsets.push(out.len());
            out.extend(format!("{} 0 obj\n", offsets.len()).bytes());
            out.extend(body);
            out.extend(b"\nendobj\n");
        }
        fn stream(entries: &str, data: &[u8]) -> Vec<u8> {
            let mut body = format!("<<{entries}/Length {}>>stream\n", data.len()).into_bytes();
            body.extend(data);
            body.extend(b"\nendstream");
            body
        }

        let mut out = b"%PDF-1.5\n".to_vec();
        let mut offsets = Vec::new();
        let compressed = format!("7 0 ({})", "a".repeat(filler)).into_bytes();
        for body in [
            b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
            b"<</Type/Pages/Count 1/Kids[3 0 R]>>".to_vec(),
            b"<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 300]/Contents 4 0 R\
              /Resources<</Font<</F1 5 0 R>>>>>>"
                .to_vec(),
            stream("", page_text("Normal").as_bytes()),
            b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".to_vec(),
            stream(
                "/Type/ObjStm/N 1/First 4/Filter/FlateDecode",
                &flate(compressed),
            ),
        ] {
            object(&mut out, &mut offsets, &body);
        }
        // Entries are (type, offset or containing stream, generation or index).
        let xref = out.len();
        let mut rows = vec![(0u8, 0usize, u16::MAX)];
        rows.extend(offsets.iter().map(|&offset| (1, offset, 0)));
        rows.extend([(2, 6, 0), (1, xref, 0)]);
        let table: Vec<u8> = rows
            .iter()
            .flat_map(|&(kind, offset, index)| {
                let mut row = vec![kind];
                row.extend((offset as u32).to_be_bytes());
                row.extend(index.to_be_bytes());
                row
            })
            .collect();
        // Object 7 lives in the object stream, so the XRef stream is object 8.
        out.extend(b"8 0 obj\n");
        out.extend(stream("/Type/XRef/Size 9/W[1 4 2]/Root 1 0 R", &table));
        out.extend(format!("\nendobj\nstartxref\n{xref}\n%%EOF\n").bytes());
        out
    }

    #[test]
    fn a_large_object_stream_does_not_reject_the_document() {
        for filler in [1024 * 1024, 5 * 1024 * 1024] {
            let bytes = pdf_with_object_stream(filler);
            assert!(bytes.len() < MAX_FILE_BYTES);
            let sections = extract(&bytes).into_result().unwrap();
            assert_eq!(
                sections[0].text.trim(),
                "Normal",
                "filler of {filler} bytes"
            );
        }
    }

    #[test]
    fn a_document_of_only_undecodable_characters_has_no_text() {
        let content = "BT /F1 12 Tf 20 200 Td <00010002> Tj ET";
        let bytes = build_pdf_with_font(&[content, content], to_unicode_font);
        assert!(matches!(
            extract(&bytes),
            Reply::Unreadable(Unreadable::NoText)
        ));
    }

    #[test]
    fn the_text_limit_counts_replacement_characters() {
        // 100,000 NULs are under the limit as extracted, and three times that once replaced.
        let content = format!(
            "BT /F1 12 Tf 20 200 Td <0003{}> Tj ET",
            "0001".repeat(100_000)
        );
        let bytes = build_pdf_with_font(&[&content], to_unicode_font);
        assert!(matches!(extract(&bytes), Reply::TooLarge));
    }

    #[test]
    fn every_page_with_text_is_kept_in_order() {
        let bytes = build_pdf(&[&page_text("First"), &page_text("Second")]);
        let sections = extract(&bytes).into_result().unwrap();
        let pages: Vec<_> = sections.iter().map(|section| section.page).collect();
        assert_eq!(pages, [Some(1), Some(2)]);
        assert_eq!(sections[1].text.trim(), "Second");
    }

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
            tokio::time::sleep(Duration::from_millis(2500)).await;
            drop(held);
        });
        // The queue wait (2.5 s) is longer than the deadline (2 s) but the worker is fast. The
        // deadline leaves room for a loaded machine to start the shell.
        let error = read_with(&worker, &slots, Duration::from_secs(2), CAP, b"%PDF")
            .await
            .unwrap_err();
        release.await.unwrap();
        assert_eq!(error.code, ErrorCode::DocumentTooLarge);
    }

    /// A zlib stream that inflates to `1 + 258 * matches` zero bytes in about 13 bits per 258
    /// bytes (fixed Huffman block: one literal, then length-258 distance-1 matches). Built by
    /// hand so no compression crate is needed.
    fn zlib_zero_bomb(matches: usize) -> Vec<u8> {
        let mut bits: Vec<bool> = Vec::new();
        let mut code = |value: u32, length: u32| {
            for shift in (0..length).rev() {
                bits.push(value >> shift & 1 == 1);
            }
        };
        code(1, 1); // final block
        bits_lsb(&mut code, 1, 2); // fixed Huffman
        code(0x30, 8); // literal 0
        for _ in 0..matches {
            code(0xc5, 8); // length 258
            code(0, 5); // distance 1
        }
        code(0, 7); // end of block
        let mut out = vec![0x78, 0x9c];
        for chunk in bits.chunks(8) {
            let mut byte = 0u8;
            for (index, bit) in chunk.iter().enumerate() {
                byte |= u8::from(*bit) << index;
            }
            out.push(byte);
        }
        let length = (1 + 258 * matches) as u32;
        out.extend((((length % 65521) << 16) | 1).to_be_bytes());
        out
    }

    /// Writes a multi-bit header field least significant bit first, as DEFLATE does.
    fn bits_lsb(code: &mut impl FnMut(u32, u32), value: u32, length: u32) {
        for shift in 0..length {
            code(value >> shift & 1, 1);
        }
    }

    #[test]
    fn a_decompression_bomb_is_unreadable() {
        use lopdf::{dictionary, Stream};
        // 20 MiB of zeros in about 100 KiB, over the 16 MiB stream limit.
        let bomb = zlib_zero_bomb(20 * 1024 * 1024 / 258);
        assert!(bomb.len() < 200 * 1024);
        let bytes = build_pdf_with_font(&["BT ET"], |doc| {
            let id = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1",
            "BaseFont" => "Helvetica" });
            // The bomb is an unused stream that loading must still decode safely.
            doc.add_object(Stream::new(dictionary! { "Filter" => "FlateDecode" }, bomb));
            id
        });
        assert!(matches!(extract(&bytes), Reply::Unreadable(_)));
    }

    #[test]
    fn a_bomb_as_page_content_is_unreadable() {
        let bomb = zlib_zero_bomb(20 * 1024 * 1024 / 258);
        let mut doc = Document::load_mem(&build_pdf(&["BT ET"])).unwrap();
        let content = doc
            .page_iter()
            .next()
            .and_then(|page| doc.get_page_contents(page).first().copied())
            .unwrap();
        let stream = doc
            .get_object_mut(content)
            .unwrap()
            .as_stream_mut()
            .unwrap();
        stream.dict.set("Filter", "FlateDecode");
        stream.content = bomb;
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).unwrap();
        assert!(matches!(
            extract(&bytes),
            Reply::Unreadable(Unreadable::PageText)
        ));
    }

    fn encrypted_pdf(user_password: &str) -> Vec<u8> {
        use lopdf::{EncryptionState, EncryptionVersion, Permissions};
        let mut doc = Document::load_mem(&build_pdf(&[&page_text("Locked text")])).unwrap();
        let id = lopdf::Object::string_literal(*b"0123456789abcdef");
        doc.trailer.set("ID", vec![id.clone(), id]);
        let state = EncryptionState::try_from(EncryptionVersion::V2 {
            document: &doc,
            owner_password: "owner",
            user_password,
            key_length: 128,
            permissions: Permissions::all(),
        })
        .unwrap();
        doc.encrypt(&state).unwrap();
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).unwrap();
        bytes
    }

    #[test]
    fn a_password_protected_pdf_is_unreadable() {
        let bytes = encrypted_pdf("secret");
        assert!(matches!(
            extract(&bytes),
            Reply::Unreadable(Unreadable::Encrypted)
        ));
    }

    #[test]
    fn a_pdf_encrypted_with_an_empty_user_password_is_read() {
        let sections = extract(&encrypted_pdf("")).into_result().unwrap();
        assert_eq!(sections[0].text.trim(), "Locked text");
    }

    #[cfg(unix)]
    async fn assert_process_gone(pid_file: &Path) {
        let pid = std::fs::read_to_string(pid_file)
            .unwrap()
            .trim()
            .to_string();
        for _ in 0..50 {
            let alive = std::process::Command::new("kill")
                .args(["-0", &pid])
                .stderr(Stdio::null())
                .status()
                .unwrap()
                .success();
            if !alive {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("worker process {pid} is still running");
    }

    /// Shell lines that turn the stub into one process holding about `count` times 4 MiB, then
    /// run `then`. `awk` replaces the shell, so the memory belongs to the worker's own pid.
    #[cfg(unix)]
    fn grow(count: usize, then: &str) -> String {
        format!(
            "exec awk 'BEGIN {{ s = \"x\"; for (i = 0; i < 22; i++) s = s s; \
             for (i = 0; i < {count}; i++) a[i] = i s; {then} }}'"
        )
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_worker_over_the_memory_limit_is_killed_before_the_deadline() {
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("pid");
        // Grows to about 256 MiB and no further, then exits by itself if nothing kills it.
        let worker = stub_worker(
            dir.path(),
            &format!(
                "echo $$ > '{}'\n{}",
                pid_file.display(),
                grow(64, "system(\"exec sleep 20 >/dev/null 2>&1\")")
            ),
        );
        let slots = Semaphore::new(1);
        let started = std::time::Instant::now();
        let error = read_with(
            &worker,
            &slots,
            Duration::from_secs(60),
            64 * 1024 * 1024,
            b"%PDF",
        )
        .await
        .unwrap_err();
        let elapsed = started.elapsed();
        assert_eq!(error.code, ErrorCode::DocumentUnreadable);
        assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
        assert_process_gone(&pid_file).await;
        assert_eq!(slots.available_permits(), 1);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_worker_under_the_memory_limit_succeeds() {
        // About 32 MiB, held long enough to be measured several times.
        let then = "system(\"sleep 1\"); print \"{\\\"Text\\\":[{\\\"page\\\":1,\\\"text\\\":\\\"stub\\\"}]}\"";
        let dir = tempfile::tempdir().unwrap();
        let worker = stub_worker(dir.path(), &grow(8, then));
        let slots = Semaphore::new(1);
        let sections = read_with(
            &worker,
            &slots,
            Duration::from_secs(30),
            512 * 1024 * 1024,
            b"%PDF",
        )
        .await
        .unwrap();
        assert_eq!(sections[0].text, "stub");
    }

    #[cfg(unix)]
    async fn read_stub(
        body: &str,
        deadline: Duration,
    ) -> (Result<Vec<DocumentSection>, AppError>, Duration) {
        let dir = tempfile::tempdir().unwrap();
        let worker = stub_worker(dir.path(), body);
        let slots = Semaphore::new(1);
        let started = std::time::Instant::now();
        let result = read_with(&worker, &slots, deadline, CAP, b"%PDF").await;
        (result, started.elapsed())
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_stalled_worker_is_killed_at_the_deadline() {
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("pid");
        let worker = stub_worker(
            dir.path(),
            &format!("echo $$ > '{}'\nexec sleep 30", pid_file.display()),
        );
        let slots = Semaphore::new(1);
        // Long enough for a loaded machine to start the shell, which writes its pid first.
        let deadline = Duration::from_secs(2);
        let started = std::time::Instant::now();
        let error = read_with(&worker, &slots, deadline, CAP, b"%PDF")
            .await
            .unwrap_err();
        let elapsed = started.elapsed();
        assert_eq!(error.code, ErrorCode::DocumentUnreadable);
        assert!(elapsed >= deadline, "{elapsed:?}");
        assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");

        assert_process_gone(&pid_file).await;
        // The slot is free again.
        assert_eq!(slots.available_permits(), 1);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_worker_reply_over_the_cap_is_unreadable() {
        let body = "cat >/dev/null\nhead -c 3000000 /dev/zero | tr '\\0' 'a'";
        let (result, _) = read_stub(body, Duration::from_secs(5)).await;
        assert_eq!(result.unwrap_err().code, ErrorCode::DocumentUnreadable);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_crashing_worker_is_unreadable() {
        let (result, _) = read_stub("cat >/dev/null\nexit 3", Duration::from_secs(5)).await;
        assert_eq!(result.unwrap_err().code, ErrorCode::DocumentUnreadable);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_worker_that_exits_without_reading_is_unreadable() {
        let (result, _) = read_stub("exit 1", Duration::from_secs(5)).await;
        assert_eq!(result.unwrap_err().code, ErrorCode::DocumentUnreadable);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_malformed_worker_reply_is_unreadable() {
        let (result, _) =
            read_stub("cat >/dev/null\necho 'not json'", Duration::from_secs(5)).await;
        assert_eq!(result.unwrap_err().code, ErrorCode::DocumentUnreadable);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_missing_worker_executable_is_unreadable() {
        let slots = Semaphore::new(1);
        let error = read_with(
            Path::new("/nonexistent/worker"),
            &slots,
            DEADLINE,
            CAP,
            b"%PDF",
        )
        .await
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::DocumentUnreadable);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_worker_reply_is_returned_as_text() {
        let body = r#"cat >/dev/null
echo '{"Text":[{"page":1,"text":"stub"}]}'"#;
        let (result, _) = read_stub(body, Duration::from_secs(5)).await;
        let sections = result.unwrap();
        assert_eq!(sections[0].text, "stub");
    }
}
