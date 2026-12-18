//! Low-level GGUF header reader over any [`Read`].

use std::collections::BTreeMap;
use std::io::{self, Read};

use super::GgufError;

/// GGUF magic bytes.
pub const MAGIC: &[u8; 4] = b"GGUF";
/// Largest key length accepted.
const MAX_KEY_LEN: u64 = 64 * 1024;
/// Largest KV count accepted (sanity bound against corrupt files).
const MAX_KV_COUNT: u64 = 1 << 20;
/// Most memory kept for the values of one header: guards against files made of thousands of
/// large strings/arrays that each pass the per-value limits.
const MAX_KEPT_BYTES: u64 = 64 * 1024 * 1024;
/// Nesting depth limit for arrays.
const MAX_ARRAY_DEPTH: u32 = 8;

/// A GGUF metadata value type (SPEC §4.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GgufValueType {
    /// 0
    U8,
    /// 1
    I8,
    /// 2
    U16,
    /// 3
    I16,
    /// 4
    U32,
    /// 5
    I32,
    /// 6
    F32,
    /// 7
    Bool,
    /// 8
    String,
    /// 9
    Array,
    /// 10
    U64,
    /// 11
    I64,
    /// 12
    F64,
}

impl GgufValueType {
    /// Converts the on-disk type id.
    pub fn from_u32(id: u32) -> Result<Self, GgufError> {
        Ok(match id {
            0 => Self::U8,
            1 => Self::I8,
            2 => Self::U16,
            3 => Self::I16,
            4 => Self::U32,
            5 => Self::I32,
            6 => Self::F32,
            7 => Self::Bool,
            8 => Self::String,
            9 => Self::Array,
            10 => Self::U64,
            11 => Self::I64,
            12 => Self::F64,
            other => return Err(GgufError::InvalidValueType(other)),
        })
    }

    /// Fixed encoded size in bytes, `None` for strings and arrays.
    pub fn fixed_size(self) -> Option<u64> {
        match self {
            Self::U8 | Self::I8 | Self::Bool => Some(1),
            Self::U16 | Self::I16 => Some(2),
            Self::U32 | Self::I32 | Self::F32 => Some(4),
            Self::U64 | Self::I64 | Self::F64 => Some(8),
            Self::String | Self::Array => None,
        }
    }
}

/// A parsed GGUF metadata value.
#[derive(Debug, Clone, PartialEq)]
pub enum GgufValue {
    /// u8
    U8(u8),
    /// i8
    I8(i8),
    /// u16
    U16(u16),
    /// i16
    I16(i16),
    /// u32
    U32(u32),
    /// i32
    I32(i32),
    /// f32
    F32(f32),
    /// bool
    Bool(bool),
    /// UTF-8 string
    String(String),
    /// Array of values
    Array(Vec<GgufValue>),
    /// u64
    U64(u64),
    /// i64
    I64(i64),
    /// f64
    F64(f64),
    /// A string or array too large to keep; skipped without allocating.
    Skipped {
        /// Original value type.
        value_type: GgufValueType,
        /// Number of items (array) or bytes (string).
        len: u64,
    },
}

impl GgufValue {
    /// Returns the value as an unsigned integer when it is a non-negative integer.
    pub fn as_u64(&self) -> Option<u64> {
        match *self {
            Self::U8(v) => Some(v.into()),
            Self::U16(v) => Some(v.into()),
            Self::U32(v) => Some(v.into()),
            Self::U64(v) => Some(v),
            Self::I8(v) => u64::try_from(v).ok(),
            Self::I16(v) => u64::try_from(v).ok(),
            Self::I32(v) => u64::try_from(v).ok(),
            Self::I64(v) => u64::try_from(v).ok(),
            _ => None,
        }
    }

    /// Returns the string content if this is a kept string.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s),
            _ => None,
        }
    }
}

/// Limits controlling what the reader keeps in memory.
#[derive(Debug, Clone, Copy)]
pub struct ReadOptions {
    /// Arrays longer than this are skipped (recorded as [`GgufValue::Skipped`]).
    pub max_kept_array_len: u64,
    /// Strings longer than this are skipped.
    pub max_kept_string_len: u64,
    /// Stop at the first `tokenizer.*` key once the required metadata keys were read.
    pub early_stop: bool,
}

impl Default for ReadOptions {
    fn default() -> Self {
        Self {
            max_kept_array_len: 4096,
            max_kept_string_len: 1024 * 1024,
            early_stop: true,
        }
    }
}

/// Result of reading a GGUF header.
#[derive(Debug, Clone, PartialEq)]
pub struct RawHeader {
    /// GGUF version (2 or 3).
    pub version: u32,
    /// Number of tensors declared in the header.
    pub tensor_count: u64,
    /// Number of KV pairs declared in the header.
    pub kv_count: u64,
    /// KV pairs read so far.
    pub entries: BTreeMap<String, GgufValue>,
    /// True if parsing stopped before the last KV pair.
    pub stopped_early: bool,
}

/// Reads a GGUF header and its KV pairs.
///
/// With `early_stop`, parsing ends at the first key starting with `tokenizer.` once
/// `general.architecture`, `{arch}.block_count`, `{arch}.embedding_length` and
/// `{arch}.attention.head_count` were collected: the large tokenizer arrays are never read.
pub fn read_header<R: Read>(r: &mut R, opts: &ReadOptions) -> Result<RawHeader, GgufError> {
    let mut magic = [0u8; 4];
    read_exact(r, &mut magic)?;
    if &magic != MAGIC {
        return Err(GgufError::BadMagic(magic));
    }
    let version = read_u32(r)?;
    if version != 2 && version != 3 {
        return Err(GgufError::UnsupportedVersion(version));
    }
    let tensor_count = read_u64(r)?;
    let kv_count = read_u64(r)?;
    if kv_count > MAX_KV_COUNT {
        return Err(GgufError::Invalid(format!(
            "implausible KV count {kv_count}"
        )));
    }

    let mut entries = BTreeMap::new();
    let mut budget = MAX_KEPT_BYTES;
    let mut stopped_early = false;
    for _ in 0..kv_count {
        let key_len = read_u64(r)?;
        if key_len > MAX_KEY_LEN {
            return Err(GgufError::Invalid(format!(
                "key length {key_len} too large"
            )));
        }
        let key = read_string_bytes(r, key_len)?;
        if opts.early_stop && key.starts_with("tokenizer.") && required_present(&entries) {
            stopped_early = true;
            break;
        }
        let ty = GgufValueType::from_u32(read_u32(r)?)?;
        let value = read_value(r, ty, opts, 0, &mut budget)?;
        entries.insert(key, value);
    }
    Ok(RawHeader {
        version,
        tensor_count,
        kv_count,
        entries,
        stopped_early,
    })
}

fn required_present(entries: &BTreeMap<String, GgufValue>) -> bool {
    let Some(arch) = entries
        .get("general.architecture")
        .and_then(GgufValue::as_str)
    else {
        return false;
    };
    ["block_count", "embedding_length", "attention.head_count"]
        .iter()
        .all(|k| entries.contains_key(&format!("{arch}.{k}")))
}

fn read_value<R: Read>(
    r: &mut R,
    ty: GgufValueType,
    opts: &ReadOptions,
    depth: u32,
    budget: &mut u64,
) -> Result<GgufValue, GgufError> {
    // Every kept value costs at least its in-memory size.
    spend(budget, 32)?;
    Ok(match ty {
        GgufValueType::U8 => GgufValue::U8(read_array::<R, 1>(r)?[0]),
        GgufValueType::I8 => GgufValue::I8(i8::from_le_bytes(read_array::<R, 1>(r)?)),
        GgufValueType::U16 => GgufValue::U16(u16::from_le_bytes(read_array::<R, 2>(r)?)),
        GgufValueType::I16 => GgufValue::I16(i16::from_le_bytes(read_array::<R, 2>(r)?)),
        GgufValueType::U32 => GgufValue::U32(u32::from_le_bytes(read_array::<R, 4>(r)?)),
        GgufValueType::I32 => GgufValue::I32(i32::from_le_bytes(read_array::<R, 4>(r)?)),
        GgufValueType::F32 => GgufValue::F32(f32::from_le_bytes(read_array::<R, 4>(r)?)),
        GgufValueType::U64 => GgufValue::U64(u64::from_le_bytes(read_array::<R, 8>(r)?)),
        GgufValueType::I64 => GgufValue::I64(i64::from_le_bytes(read_array::<R, 8>(r)?)),
        GgufValueType::F64 => GgufValue::F64(f64::from_le_bytes(read_array::<R, 8>(r)?)),
        GgufValueType::Bool => match read_array::<R, 1>(r)?[0] {
            0 => GgufValue::Bool(false),
            1 => GgufValue::Bool(true),
            other => {
                return Err(GgufError::Invalid(format!("invalid bool byte {other}")));
            }
        },
        GgufValueType::String => {
            let len = read_u64(r)?;
            if len > opts.max_kept_string_len {
                skip(r, len)?;
                GgufValue::Skipped {
                    value_type: GgufValueType::String,
                    len,
                }
            } else {
                spend(budget, len)?;
                GgufValue::String(read_string_bytes(r, len)?)
            }
        }
        GgufValueType::Array => {
            if depth >= MAX_ARRAY_DEPTH {
                return Err(GgufError::Invalid("arrays nested too deeply".into()));
            }
            let elem = GgufValueType::from_u32(read_u32(r)?)?;
            let len = read_u64(r)?;
            if len > opts.max_kept_array_len {
                skip_array(r, elem, len, depth)?;
                GgufValue::Skipped {
                    value_type: GgufValueType::Array,
                    len,
                }
            } else {
                let mut items = Vec::new();
                for _ in 0..len {
                    items.push(read_value(r, elem, opts, depth + 1, budget)?);
                }
                GgufValue::Array(items)
            }
        }
    })
}

fn spend(budget: &mut u64, n: u64) -> Result<(), GgufError> {
    *budget = budget
        .checked_sub(n)
        .ok_or_else(|| GgufError::Invalid("header metadata is too large".into()))?;
    Ok(())
}

fn skip_array<R: Read>(
    r: &mut R,
    elem: GgufValueType,
    len: u64,
    depth: u32,
) -> Result<(), GgufError> {
    if let Some(size) = elem.fixed_size() {
        let bytes = size
            .checked_mul(len)
            .ok_or_else(|| GgufError::Invalid("array size overflow".into()))?;
        return skip(r, bytes);
    }
    for _ in 0..len {
        match elem {
            GgufValueType::String => {
                let n = read_u64(r)?;
                skip(r, n)?;
            }
            GgufValueType::Array => {
                if depth + 1 >= MAX_ARRAY_DEPTH {
                    return Err(GgufError::Invalid("arrays nested too deeply".into()));
                }
                let inner = GgufValueType::from_u32(read_u32(r)?)?;
                let n = read_u64(r)?;
                skip_array(r, inner, n, depth + 1)?;
            }
            _ => return Err(GgufError::Invalid("unexpected array element type".into())),
        }
    }
    Ok(())
}

fn skip<R: Read>(r: &mut R, n: u64) -> Result<(), GgufError> {
    let copied = io::copy(&mut r.take(n), &mut io::sink()).map_err(map_io)?;
    if copied == n {
        Ok(())
    } else {
        Err(GgufError::Truncated)
    }
}

fn read_string_bytes<R: Read>(r: &mut R, len: u64) -> Result<String, GgufError> {
    let mut buf = Vec::new();
    let read = r.take(len).read_to_end(&mut buf).map_err(map_io)? as u64;
    if read != len {
        return Err(GgufError::Truncated);
    }
    String::from_utf8(buf).map_err(|_| GgufError::Invalid("string is not valid UTF-8".into()))
}

fn read_exact<R: Read>(r: &mut R, buf: &mut [u8]) -> Result<(), GgufError> {
    r.read_exact(buf).map_err(map_io)
}

fn read_array<R: Read, const N: usize>(r: &mut R) -> Result<[u8; N], GgufError> {
    let mut buf = [0u8; N];
    read_exact(r, &mut buf)?;
    Ok(buf)
}

fn read_u32<R: Read>(r: &mut R) -> Result<u32, GgufError> {
    Ok(u32::from_le_bytes(read_array::<R, 4>(r)?))
}

fn read_u64<R: Read>(r: &mut R) -> Result<u64, GgufError> {
    Ok(u64::from_le_bytes(read_array::<R, 8>(r)?))
}

fn map_io(e: io::Error) -> GgufError {
    if e.kind() == io::ErrorKind::UnexpectedEof {
        GgufError::Truncated
    } else {
        GgufError::Io(e)
    }
}
