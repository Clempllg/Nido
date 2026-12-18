//! GGUF metadata reader (SPEC §4.2), for local files and remote URLs via HTTP `Range`.

mod metadata;
mod range_reader;
mod reader;
#[cfg(test)]
pub(crate) mod test_util;

use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};

pub use metadata::GgufMetadata;
pub use range_reader::{range_http_status, RangeHttpStatus, RangeReader, CHUNK_SIZE, MAX_FETCHED};
pub use reader::{read_header, GgufValue, GgufValueType, RawHeader, ReadOptions, MAGIC};

/// Errors raised while reading GGUF files.
#[derive(Debug, thiserror::Error)]
pub enum GgufError {
    /// The file does not start with `GGUF`.
    #[error("not a GGUF file (magic {0:?})")]
    BadMagic([u8; 4]),
    /// Only versions 2 and 3 are supported.
    #[error("unsupported GGUF version {0} (only 2 and 3 are supported)")]
    UnsupportedVersion(u32),
    /// A metadata value has an unknown type id.
    #[error("invalid GGUF value type {0}")]
    InvalidValueType(u32),
    /// A required metadata key is absent.
    #[error("missing required GGUF key `{0}`")]
    MissingKey(String),
    /// The data ended before the header was complete.
    #[error("GGUF data is truncated")]
    Truncated,
    /// The header is structurally invalid.
    #[error("invalid GGUF header: {0}")]
    Invalid(String),
    /// An I/O or network error.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// The background task failed.
    #[error("task failed: {0}")]
    Task(String),
}

/// Reads metadata from any reader (early stop enabled).
pub fn read_metadata<R: Read>(reader: &mut R) -> Result<GgufMetadata, GgufError> {
    let header = read_header(reader, &ReadOptions::default())?;
    GgufMetadata::from_header(&header)
}

/// Reads metadata from a local file (blocking).
pub fn read_metadata_from_path(path: &Path) -> Result<GgufMetadata, GgufError> {
    let mut r = BufReader::new(File::open(path)?);
    read_metadata(&mut r)
}

/// Reads `tokenizer.chat_template` from a local file (blocking). Reads the whole header, so
/// it is slower than [`read_metadata_from_path`]; callers cache the answer.
pub fn read_chat_template_from_path(path: &Path) -> Result<Option<String>, GgufError> {
    let mut r = BufReader::new(File::open(path)?);
    let opts = ReadOptions {
        early_stop: false,
        ..ReadOptions::default()
    };
    let header = read_header(&mut r, &opts)?;
    Ok(header
        .entries
        .get("tokenizer.chat_template")
        .and_then(GgufValue::as_str)
        .map(str::to_string))
}

/// Whether a chat template exposes a thinking switch (`enable_thinking`, as in Qwen3-style
/// templates), which llama-server drives with `chat_template_kwargs`.
pub fn template_supports_thinking(template: &str) -> bool {
    template.contains("enable_thinking")
}

/// Whether the model file at `path` has a thinking toggle; `false` when it cannot be read.
pub fn supports_thinking(path: &Path) -> bool {
    read_chat_template_from_path(path)
        .ok()
        .flatten()
        .is_some_and(|t| template_supports_thinking(&t))
}

/// Reads metadata from a remote URL with HTTP `Range` requests (blocking).
pub fn read_metadata_from_url(
    url: &str,
    user_agent: &str,
    bearer_token: Option<&str>,
) -> Result<GgufMetadata, GgufError> {
    let mut r = RangeReader::new(url, user_agent, bearer_token)?;
    read_metadata(&mut r)
}

impl GgufError {
    /// The HTTP status of a failed remote range request, if this error is one.
    pub fn http_status(&self) -> Option<u16> {
        match self {
            Self::Io(e) => range_http_status(e),
            _ => None,
        }
    }
}

/// Reads metadata from an already resolved (possibly signed) URL, never following redirects.
/// `bearer_token` must be `None` unless the URL is on the Hugging Face origin.
pub fn read_metadata_from_resolved_url(
    url: &str,
    user_agent: &str,
    bearer_token: Option<&str>,
) -> Result<GgufMetadata, GgufError> {
    let mut r = RangeReader::new_direct(url, user_agent, bearer_token)?;
    read_metadata(&mut r)
}

/// Async wrapper around [`read_metadata_from_resolved_url`] (runs on a blocking thread).
pub async fn inspect_resolved_url(
    url: String,
    user_agent: String,
    bearer_token: Option<String>,
) -> Result<GgufMetadata, GgufError> {
    tokio::task::spawn_blocking(move || {
        read_metadata_from_resolved_url(&url, &user_agent, bearer_token.as_deref())
    })
    .await
    .map_err(|e| GgufError::Task(e.to_string()))?
}

/// Async wrapper around [`read_metadata_from_path`] (runs on a blocking thread).
pub async fn inspect_path(path: PathBuf) -> Result<GgufMetadata, GgufError> {
    tokio::task::spawn_blocking(move || read_metadata_from_path(&path))
        .await
        .map_err(|e| GgufError::Task(e.to_string()))?
}

/// Async wrapper around [`read_metadata_from_url`] (runs on a blocking thread).
pub async fn inspect_url(
    url: String,
    user_agent: String,
    bearer_token: Option<String>,
) -> Result<GgufMetadata, GgufError> {
    tokio::task::spawn_blocking(move || {
        read_metadata_from_url(&url, &user_agent, bearer_token.as_deref())
    })
    .await
    .map_err(|e| GgufError::Task(e.to_string()))?
}

/// Parses a split-model file name (`name-00002-of-00005.gguf`) into `(index, total)`.
pub fn parse_split(file_name: &str) -> Option<(u32, u32)> {
    let stem = file_name.strip_suffix(".gguf").or_else(|| {
        file_name
            .len()
            .checked_sub(5)
            .and_then(|i| file_name.get(i..))
            .filter(|s| s.eq_ignore_ascii_case(".gguf"))
            .map(|_| &file_name[..file_name.len() - 5])
    })?;
    let (rest, total) = stem.rsplit_once("-of-")?;
    let (_, index) = rest.rsplit_once('-')?;
    if index.len() != 5 || total.len() != 5 {
        return None;
    }
    Some((index.parse().ok()?, total.parse().ok()?))
}

/// Whether a file name is a non-first part of a split model (metadata lives in part 1 only).
pub fn is_secondary_split_part(file_name: &str) -> bool {
    matches!(parse_split(file_name), Some((i, _)) if i != 1)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::test_util::*;
    use super::*;

    fn minimal(version: u32) -> GgufBuilder {
        GgufBuilder::new(version)
            .kv("general.architecture", V::Str("llama".into()))
            .kv("llama.block_count", V::U32(32))
            .kv("llama.embedding_length", V::U32(4096))
            .kv("llama.attention.head_count", V::U32(32))
    }

    #[test]
    fn parses_v2_and_v3() {
        for version in [2, 3] {
            let bytes = minimal(version).build();
            let m = read_metadata(&mut Cursor::new(bytes)).unwrap();
            assert_eq!(m.architecture, "llama");
            assert_eq!(m.block_count, 32);
            assert_eq!(m.embedding_length, 4096);
            assert_eq!(m.head_count, 32);
            assert_eq!(m.head_count_kv, 32, "defaults to head_count");
            assert_eq!(m.context_length, None);
            assert!(!m.has_chat_template);
        }
    }

    #[test]
    fn rejects_v1_and_future_versions() {
        for v in [1, 4] {
            let bytes = minimal(v).build();
            assert!(matches!(
                read_metadata(&mut Cursor::new(bytes)),
                Err(GgufError::UnsupportedVersion(x)) if x == v
            ));
        }
    }

    #[test]
    fn rejects_bad_magic() {
        let mut bytes = minimal(3).build();
        bytes[0] = b'X';
        assert!(matches!(
            read_metadata(&mut Cursor::new(bytes)),
            Err(GgufError::BadMagic(_))
        ));
    }

    #[test]
    fn parses_every_value_type() {
        let bytes = GgufBuilder::new(3)
            .kv("t.u8", V::U8(200))
            .kv("t.i8", V::I8(-5))
            .kv("t.u16", V::U16(65000))
            .kv("t.i16", V::I16(-30000))
            .kv("t.u32", V::U32(4_000_000_000))
            .kv("t.i32", V::I32(-2_000_000_000))
            .kv("t.f32", V::F32(1.5))
            .kv("t.bool_t", V::Bool(true))
            .kv("t.bool_f", V::Bool(false))
            .kv("t.str", V::Str("héllo".into()))
            .kv("t.u64", V::U64(u64::MAX))
            .kv("t.i64", V::I64(i64::MIN))
            .kv("t.f64", V::F64(2.25))
            .kv("t.arr_u32", V::Array(4, vec![V::U32(1), V::U32(2)]))
            .kv(
                "t.arr_str",
                V::Array(8, vec![V::Str("a".into()), V::Str("bc".into())]),
            )
            .kv(
                "t.nested",
                V::Array(9, vec![V::Array(5, vec![V::I32(7)]), V::Array(5, vec![])]),
            )
            .kv("t.empty", V::Array(0, vec![]))
            .kv("t.last", V::U32(99))
            .build();
        let opts = ReadOptions {
            early_stop: false,
            ..ReadOptions::default()
        };
        let h = read_header(&mut Cursor::new(bytes), &opts).unwrap();
        let e = &h.entries;
        assert_eq!(e["t.u8"], GgufValue::U8(200));
        assert_eq!(e["t.i8"], GgufValue::I8(-5));
        assert_eq!(e["t.u16"], GgufValue::U16(65000));
        assert_eq!(e["t.i16"], GgufValue::I16(-30000));
        assert_eq!(e["t.u32"], GgufValue::U32(4_000_000_000));
        assert_eq!(e["t.i32"], GgufValue::I32(-2_000_000_000));
        assert_eq!(e["t.f32"], GgufValue::F32(1.5));
        assert_eq!(e["t.bool_t"], GgufValue::Bool(true));
        assert_eq!(e["t.bool_f"], GgufValue::Bool(false));
        assert_eq!(e["t.str"], GgufValue::String("héllo".into()));
        assert_eq!(e["t.u64"], GgufValue::U64(u64::MAX));
        assert_eq!(e["t.i64"], GgufValue::I64(i64::MIN));
        assert_eq!(e["t.f64"], GgufValue::F64(2.25));
        assert_eq!(
            e["t.arr_u32"],
            GgufValue::Array(vec![GgufValue::U32(1), GgufValue::U32(2)])
        );
        assert_eq!(
            e["t.arr_str"],
            GgufValue::Array(vec![
                GgufValue::String("a".into()),
                GgufValue::String("bc".into())
            ])
        );
        assert_eq!(
            e["t.nested"],
            GgufValue::Array(vec![
                GgufValue::Array(vec![GgufValue::I32(7)]),
                GgufValue::Array(vec![])
            ])
        );
        assert_eq!(e["t.empty"], GgufValue::Array(vec![]));
        assert_eq!(e["t.last"], GgufValue::U32(99), "stream stayed aligned");
        assert!(!h.stopped_early);
        assert_eq!(h.kv_count, 18);
    }

    #[test]
    fn value_type_ids_match_spec() {
        for (id, ty) in [
            (0, GgufValueType::U8),
            (1, GgufValueType::I8),
            (2, GgufValueType::U16),
            (3, GgufValueType::I16),
            (4, GgufValueType::U32),
            (5, GgufValueType::I32),
            (6, GgufValueType::F32),
            (7, GgufValueType::Bool),
            (8, GgufValueType::String),
            (9, GgufValueType::Array),
            (10, GgufValueType::U64),
            (11, GgufValueType::I64),
            (12, GgufValueType::F64),
        ] {
            assert_eq!(GgufValueType::from_u32(id).unwrap(), ty);
        }
        assert!(matches!(
            GgufValueType::from_u32(13),
            Err(GgufError::InvalidValueType(13))
        ));
    }

    #[test]
    fn unknown_value_type_in_stream_is_an_error() {
        let bytes = GgufBuilder::new(3).raw_kv("x.y", 77, vec![0; 4]).build();
        assert!(matches!(
            read_metadata(&mut Cursor::new(bytes)),
            Err(GgufError::InvalidValueType(77))
        ));
    }

    #[test]
    fn many_large_kept_strings_hit_the_memory_budget() {
        // 4096 strings of 1 MiB each: every one is under the per-value limit.
        let big = "x".repeat(1024 * 1024);
        let arr = V::Array(8, (0..4096).map(|_| V::Str(big.clone())).collect());
        let bytes = GgufBuilder::new(3).kv("t.big", arr).build();
        let opts = ReadOptions {
            early_stop: false,
            ..ReadOptions::default()
        };
        assert!(matches!(
            read_header(&mut Cursor::new(bytes), &opts),
            Err(GgufError::Invalid(_))
        ));
    }

    #[test]
    fn large_arrays_and_strings_are_skipped() {
        // 10_000 strings, 10_000 u32 and nested arrays of arrays, all above the keep limit.
        let big_strs = V::Array(8, (0..10_000).map(|i| V::Str(format!("tok{i}"))).collect());
        let big_ints = V::Array(5, (0..10_000).map(V::I32).collect());
        let big_nested = V::Array(
            9,
            (0..5000)
                .map(|_| V::Array(8, vec![V::Str("x".into()); 2]))
                .collect(),
        );
        let bytes = minimal(3)
            .kv("tokenizer.ggml.tokens", big_strs)
            .kv("tokenizer.ggml.token_type", big_ints)
            .kv("tokenizer.ggml.nested", big_nested)
            .kv(
                "tokenizer.chat_template",
                V::Str("x".repeat(2 * 1024 * 1024)),
            )
            .kv("llama.context_length", V::U32(8192))
            .build();
        let opts = ReadOptions {
            early_stop: false,
            ..ReadOptions::default()
        };
        let h = read_header(&mut Cursor::new(bytes), &opts).unwrap();
        assert!(matches!(
            h.entries["tokenizer.ggml.tokens"],
            GgufValue::Skipped { len: 10_000, .. }
        ));
        assert!(matches!(
            h.entries["tokenizer.ggml.nested"],
            GgufValue::Skipped { len: 5000, .. }
        ));
        assert!(matches!(
            h.entries["tokenizer.chat_template"],
            GgufValue::Skipped {
                value_type: GgufValueType::String,
                ..
            }
        ));
        assert_eq!(h.entries["llama.context_length"], GgufValue::U32(8192));
        let m = GgufMetadata::from_header(&h).unwrap();
        assert_eq!(m.context_length, Some(8192));
        assert!(m.has_chat_template);
    }

    #[test]
    fn detects_a_thinking_switch_in_the_chat_template() {
        assert!(template_supports_thinking(
            "{%- if enable_thinking is defined %}<think>{%- endif %}"
        ));
        assert!(!template_supports_thinking("{{ messages }}"));
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, template: &str| {
            let path = dir.path().join(name);
            let bytes = minimal(3)
                .kv("tokenizer.chat_template", V::Str(template.into()))
                .build();
            std::fs::write(&path, bytes).unwrap();
            path
        };
        assert!(supports_thinking(&write("a.gguf", "x enable_thinking y")));
        assert!(!supports_thinking(&write("b.gguf", "plain")));
        assert!(!supports_thinking(&dir.path().join("missing.gguf")));
    }

    #[test]
    fn early_stop_never_reads_tokenizer_values() {
        // The tokenizer value is garbage (invalid type id): reading it would fail.
        let bytes = minimal(3)
            .kv("llama.context_length", V::U32(4096))
            .raw_kv("tokenizer.ggml.tokens", 99, vec![])
            .build();
        let h = read_header(&mut Cursor::new(bytes), &ReadOptions::default()).unwrap();
        assert!(h.stopped_early);
        let m = GgufMetadata::from_header(&h).unwrap();
        assert_eq!(m.context_length, Some(4096));
    }

    #[test]
    fn no_early_stop_before_required_keys() {
        // Tokenizer key first: must be parsed, then parsing continues to the arch keys.
        let bytes = GgufBuilder::new(3)
            .kv("tokenizer.ggml.model", V::Str("gpt2".into()))
            .kv("general.architecture", V::Str("llama".into()))
            .kv("llama.block_count", V::U32(2))
            .kv("llama.embedding_length", V::U32(64))
            .kv("llama.attention.head_count", V::U32(4))
            .build();
        let m = read_metadata(&mut Cursor::new(bytes)).unwrap();
        assert_eq!(m.block_count, 2);
    }

    #[test]
    fn full_metadata_with_optional_keys() {
        let bytes = GgufBuilder::new(3)
            .kv("general.architecture", V::Str("gemma2".into()))
            .kv("general.name", V::Str("Gemma".into()))
            .kv("general.size_label", V::Str("9B".into()))
            .kv("general.file_type", V::U32(15))
            .kv("gemma2.context_length", V::U32(8192))
            .kv("gemma2.block_count", V::U32(42))
            .kv("gemma2.embedding_length", V::U32(3584))
            .kv("gemma2.attention.head_count", V::U32(16))
            .kv("gemma2.attention.head_count_kv", V::U32(8))
            .kv("gemma2.attention.key_length", V::U32(256))
            .kv("gemma2.attention.value_length", V::U32(256))
            .kv("gemma2.attention.sliding_window", V::U32(4096))
            .kv("tokenizer.chat_template", V::Str("{{x}}".into()))
            .build();
        let opts = ReadOptions {
            early_stop: false,
            ..ReadOptions::default()
        };
        let h = read_header(&mut Cursor::new(bytes), &opts).unwrap();
        let m = GgufMetadata::from_header(&h).unwrap();
        assert_eq!(m.name.as_deref(), Some("Gemma"));
        assert_eq!(m.size_label.as_deref(), Some("9B"));
        assert_eq!(m.file_type, Some(15));
        assert_eq!(m.head_count_kv, 8);
        assert_eq!(m.key_length, Some(256));
        assert_eq!(m.value_length, Some(256));
        assert_eq!(m.sliding_window, Some(4096));
        assert!(m.has_chat_template);
    }

    #[test]
    fn per_layer_head_count_kv_uses_max() {
        let bytes = GgufBuilder::new(3)
            .kv("general.architecture", V::Str("hybrid".into()))
            .kv("hybrid.block_count", V::U32(3))
            .kv("hybrid.embedding_length", V::U32(64))
            .kv("hybrid.attention.head_count", V::U32(8))
            .kv(
                "hybrid.attention.head_count_kv",
                V::Array(4, vec![V::U32(0), V::U32(4), V::U32(2)]),
            )
            .build();
        let m = read_metadata(&mut Cursor::new(bytes)).unwrap();
        assert_eq!(m.head_count_kv, 4);
    }

    #[test]
    fn missing_keys_are_reported() {
        let no_arch = GgufBuilder::new(3)
            .kv("llama.block_count", V::U32(1))
            .build();
        assert!(matches!(
            read_metadata(&mut Cursor::new(no_arch)),
            Err(GgufError::MissingKey(k)) if k == "general.architecture"
        ));
        let no_blocks = GgufBuilder::new(3)
            .kv("general.architecture", V::Str("mystery".into()))
            .kv("mystery.embedding_length", V::U32(8))
            .kv("mystery.attention.head_count", V::U32(2))
            .build();
        assert!(matches!(
            read_metadata(&mut Cursor::new(no_blocks)),
            Err(GgufError::MissingKey(k)) if k == "mystery.block_count"
        ));
    }

    #[test]
    fn unknown_architecture_still_parses() {
        let bytes = GgufBuilder::new(3)
            .kv("general.architecture", V::Str("brand-new-arch".into()))
            .kv("brand-new-arch.block_count", V::U32(10))
            .kv("brand-new-arch.embedding_length", V::U32(128))
            .kv("brand-new-arch.attention.head_count", V::U32(4))
            .build();
        assert_eq!(
            read_metadata(&mut Cursor::new(bytes)).unwrap().architecture,
            "brand-new-arch"
        );
    }

    #[test]
    fn truncated_files_fail_cleanly() {
        let bytes = minimal(3).kv("llama.context_length", V::U32(1)).build();
        for cut in [0, 3, 4, 10, 23, 30, bytes.len() / 2, bytes.len() - 1] {
            let r = read_metadata(&mut Cursor::new(bytes[..cut].to_vec()));
            assert!(
                matches!(r, Err(GgufError::Truncated)),
                "cut at {cut}: {r:?}"
            );
        }
        // Truncated inside a skipped array.
        let big = GgufBuilder::new(3)
            .kv("a.b", V::Array(5, (0..10_000).map(V::I32).collect()))
            .build();
        let r = read_metadata(&mut Cursor::new(big[..big.len() - 100].to_vec()));
        assert!(matches!(r, Err(GgufError::Truncated)));
    }

    #[test]
    fn rejects_implausible_kv_count_and_bad_bool() {
        let mut bytes = minimal(3).build();
        bytes[16..24].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(matches!(
            read_metadata(&mut Cursor::new(bytes)),
            Err(GgufError::Invalid(_))
        ));
        let bad_bool = GgufBuilder::new(3).raw_kv("a.b", 7, vec![2]).build();
        assert!(matches!(
            read_metadata(&mut Cursor::new(bad_bool)),
            Err(GgufError::Invalid(_))
        ));
    }

    #[test]
    fn reads_from_local_path() {
        let dir = std::env::temp_dir().join(format!("nido-gguf-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("m.gguf");
        std::fs::write(&path, minimal(3).build()).unwrap();
        assert_eq!(read_metadata_from_path(&path).unwrap().block_count, 32);
        assert!(matches!(
            read_metadata_from_path(&dir.join("missing.gguf")),
            Err(GgufError::Io(_))
        ));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn split_names() {
        assert_eq!(parse_split("model-00001-of-00003.gguf"), Some((1, 3)));
        assert_eq!(parse_split("a/model-00002-of-00003.gguf"), Some((2, 3)));
        assert_eq!(parse_split("model.gguf"), None);
        assert_eq!(parse_split("model-1-of-3.gguf"), None);
        assert!(!is_secondary_split_part("model-00001-of-00003.gguf"));
        assert!(is_secondary_split_part("model-00002-of-00003.gguf"));
        assert!(!is_secondary_split_part("model.gguf"));
    }
}
