//! Reuse a memory bandwidth assessment already recorded by Windows.

use std::{
    fs::{self, File},
    io::Read,
    path::Path,
};

use roxmltree::{Document, Node};

const MAX_REPORT_BYTES: usize = 1024 * 1024;

#[cfg(windows)]
pub(super) fn system_memory_bandwidth(total_bytes: u64) -> Option<f64> {
    let root = std::path::PathBuf::from(std::env::var_os("SystemRoot")?);
    read_latest(&root.join(r"Performance\WinSAT\DataStore"), total_bytes)
}

fn read_latest(directory: &Path, total_bytes: u64) -> Option<f64> {
    let (_, path) = fs::read_dir(directory)
        .ok()?
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let name = entry.file_name();
            let name = name.to_str()?;
            if !name.contains("Formal.Assessment")
                || !name.ends_with(".WinSAT.xml")
                || !entry.file_type().ok()?.is_file()
            {
                return None;
            }
            Some((entry.metadata().ok()?.modified().ok()?, entry.path()))
        })
        .max()?;
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take((MAX_REPORT_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > MAX_REPORT_BYTES {
        return None;
    }
    parse_report(&bytes, total_bytes)
}

fn parse_report(bytes: &[u8], total_bytes: u64) -> Option<f64> {
    let utf16;
    let xml = if let Some(bytes) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let chunks = bytes.chunks_exact(2);
        if !chunks.remainder().is_empty() {
            return None;
        }
        let units: Vec<_> = chunks
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        utf16 = String::from_utf16(&units).ok()?;
        &utf16
    } else {
        std::str::from_utf8(bytes).ok()?
    };
    let doc = Document::parse(xml).ok()?;
    let root = doc.root_element();
    if !root.has_tag_name("WinSAT") || walk(root, &["CompletionStatus"])?.text()?.trim() != "0" {
        return None;
    }
    let report_bytes = walk(root, &["SystemConfig", "Memory", "TotalPhysical", "Bytes"])?
        .text()?
        .trim()
        .parse::<u64>()
        .ok()?;
    if report_bytes != total_bytes {
        return None;
    }
    let measurement = walk(root, &["SystemMemoryBandwidth"])?;
    if walk(measurement, &["CompletionStatus"])?.text()?.trim() != "0" {
        return None;
    }
    let bandwidth = walk(measurement, &["TotalBytesPerSecond"])?;
    let unit = bandwidth.attribute("units")?;
    let is_bytes_per_second = measurement.children().any(|child| {
        child.has_tag_name("Units")
            && child.attribute("name") == Some(unit)
            && child.attribute("units") == Some("B/s")
    });
    let bytes_per_second = bandwidth.text()?.trim().parse::<f64>().ok()?;
    (is_bytes_per_second && bytes_per_second.is_finite() && bytes_per_second > 0.0)
        .then_some(bytes_per_second / 1_000_000_000.0)
}

fn walk<'a, 'input>(node: Node<'a, 'input>, path: &[&str]) -> Option<Node<'a, 'input>> {
    path.iter().try_fold(node, |parent, &tag| {
        parent.children().find(|child| child.has_tag_name(tag))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Minimal excerpt of a recorded WinSAT report. The source is in docs/gpu-bandwidth.md.
    const REPORT: &str = r#"<WinSAT>
      <SystemConfig><Memory><TotalPhysical><Bytes>10633445376</Bytes></TotalPhysical></Memory></SystemConfig>
      <SystemMemoryBandwidth>
        <Units name="bs" units="B/s"/>
        <TotalBytesPerSecond units="bs">12655235102.68526</TotalBytesPerSecond>
        <CompletionStatus>0</CompletionStatus>
      </SystemMemoryBandwidth>
      <CompletionStatus>0</CompletionStatus>
    </WinSAT>"#;
    const RAM: u64 = 10_633_445_376;

    #[test]
    fn reads_recorded_utf16_report_in_decimal_gigabytes_per_second() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory
            .path()
            .join("2014-05-31 Formal.Assessment (Recent).WinSAT.xml");
        let bytes: Vec<_> = [0xFF, 0xFE]
            .into_iter()
            .chain(REPORT.encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        fs::write(path, bytes).unwrap();

        let measurement = read_latest(directory.path(), RAM).unwrap();
        assert!((measurement - 12.655_235_102_685_26).abs() < 1e-10);
        assert_eq!(read_latest(directory.path(), RAM + 1024), None);
    }

    #[test]
    fn ignores_missing_failed_and_invalid_measurements() {
        assert_eq!(parse_report(b"<WinSAT/>", RAM), None);
        for xml in [
            REPORT.replace("B/s", "MB/s"),
            REPORT.replace("12655235102.68526", "inf"),
            REPORT.replace("12655235102.68526", "0"),
            REPORT.replace("<CompletionStatus>0", "<CompletionStatus>1"),
        ] {
            assert_eq!(parse_report(xml.as_bytes(), RAM), None);
        }
    }
}
