//! PDFs with object streams, shared by the parser's tests and the desktop worker's.
//! Assembled by hand: `lopdf::Document::save_to` drops object streams.

/// Deflates `raw` the way a real producer would.
pub fn flate(raw: Vec<u8>) -> Vec<u8> {
    let mut stream = lopdf::Stream::new(lopdf::dictionary! {}, raw);
    stream.compress().unwrap();
    assert!(stream.dict.has(b"Filter"));
    stream.content
}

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

/// A one-page PDF reading "Normal", with `count` object streams that each inflate to a little
/// over `filler` bytes, and an XRef stream pointing into them.
pub fn pdf_with_object_streams(count: usize, filler: usize) -> Vec<u8> {
    // Objects 1 to 5 are the page, then come the object streams, the object held by each of
    // them, and the XRef stream.
    let first_stream = 6;
    let first_member = first_stream + count;
    let xref_number = first_member + count;

    let mut out = b"%PDF-1.5\n".to_vec();
    let mut offsets = Vec::new();
    for body in [
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        b"<</Type/Pages/Count 1/Kids[3 0 R]>>".to_vec(),
        b"<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 300]/Contents 4 0 R\
          /Resources<</Font<</F1 5 0 R>>>>>>"
            .to_vec(),
        stream("", b"BT /F1 12 Tf 20 200 Td (Normal) Tj ET"),
        b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".to_vec(),
    ] {
        object(&mut out, &mut offsets, &body);
    }
    let text = "a".repeat(filler);
    for member in first_member..xref_number {
        let header = format!("{member} 0 ");
        let entries = format!("/Type/ObjStm/N 1/First {}/Filter/FlateDecode", header.len());
        let data = flate(format!("{header}({text})").into_bytes());
        object(&mut out, &mut offsets, &stream(&entries, &data));
    }

    // Entries are (type, offset or containing stream, generation or index).
    let xref = out.len();
    let mut rows = vec![(0u8, 0usize, u16::MAX)];
    rows.extend(offsets.iter().map(|&offset| (1, offset, 0)));
    rows.extend((first_stream..first_member).map(|container| (2, container, 0)));
    rows.push((1, xref, 0));
    let table: Vec<u8> = rows
        .iter()
        .flat_map(|&(kind, offset, index)| {
            let mut row = vec![kind];
            row.extend((offset as u32).to_be_bytes());
            row.extend(index.to_be_bytes());
            row
        })
        .collect();
    let entries = format!("/Type/XRef/Size {}/W[1 4 2]/Root 1 0 R", xref_number + 1);
    out.extend(format!("{xref_number} 0 obj\n").bytes());
    out.extend(stream(&entries, &table));
    out.extend(format!("\nendobj\nstartxref\n{xref}\n%%EOF\n").bytes());
    out
}
