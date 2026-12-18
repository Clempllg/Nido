//! Synthetic GGUF builder for tests.

/// A value to encode.
#[derive(Debug, Clone)]
pub enum V {
    U8(u8),
    I8(i8),
    U16(u16),
    I16(i16),
    U32(u32),
    I32(i32),
    F32(f32),
    Bool(bool),
    Str(String),
    /// Array: element type id and items.
    Array(u32, Vec<V>),
    U64(u64),
    I64(i64),
    F64(f64),
}

impl V {
    fn type_id(&self) -> u32 {
        match self {
            V::U8(_) => 0,
            V::I8(_) => 1,
            V::U16(_) => 2,
            V::I16(_) => 3,
            V::U32(_) => 4,
            V::I32(_) => 5,
            V::F32(_) => 6,
            V::Bool(_) => 7,
            V::Str(_) => 8,
            V::Array(..) => 9,
            V::U64(_) => 10,
            V::I64(_) => 11,
            V::F64(_) => 12,
        }
    }

    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            V::U8(v) => out.push(*v),
            V::I8(v) => out.extend(v.to_le_bytes()),
            V::U16(v) => out.extend(v.to_le_bytes()),
            V::I16(v) => out.extend(v.to_le_bytes()),
            V::U32(v) => out.extend(v.to_le_bytes()),
            V::I32(v) => out.extend(v.to_le_bytes()),
            V::F32(v) => out.extend(v.to_le_bytes()),
            V::Bool(v) => out.push(u8::from(*v)),
            V::Str(s) => {
                out.extend((s.len() as u64).to_le_bytes());
                out.extend(s.as_bytes());
            }
            V::Array(elem, items) => {
                out.extend(elem.to_le_bytes());
                out.extend((items.len() as u64).to_le_bytes());
                for i in items {
                    assert_eq!(i.type_id(), *elem, "array element type mismatch");
                    i.encode(out);
                }
            }
            V::U64(v) => out.extend(v.to_le_bytes()),
            V::I64(v) => out.extend(v.to_le_bytes()),
            V::F64(v) => out.extend(v.to_le_bytes()),
        }
    }
}

/// Builds GGUF header bytes.
pub struct GgufBuilder {
    version: u32,
    kvs: Vec<u8>,
    count: u64,
}

impl GgufBuilder {
    pub fn new(version: u32) -> Self {
        Self {
            version,
            kvs: Vec::new(),
            count: 0,
        }
    }

    pub fn kv(mut self, key: &str, value: V) -> Self {
        self.kvs.extend((key.len() as u64).to_le_bytes());
        self.kvs.extend(key.as_bytes());
        self.kvs.extend(value.type_id().to_le_bytes());
        value.encode(&mut self.kvs);
        self.count += 1;
        self
    }

    /// Adds a KV with an arbitrary type id and raw payload.
    pub fn raw_kv(mut self, key: &str, type_id: u32, payload: Vec<u8>) -> Self {
        self.kvs.extend((key.len() as u64).to_le_bytes());
        self.kvs.extend(key.as_bytes());
        self.kvs.extend(type_id.to_le_bytes());
        self.kvs.extend(payload);
        self.count += 1;
        self
    }

    pub fn build(self) -> Vec<u8> {
        let mut out = b"GGUF".to_vec();
        out.extend(self.version.to_le_bytes());
        out.extend(0u64.to_le_bytes());
        out.extend(self.count.to_le_bytes());
        out.extend(self.kvs);
        out
    }
}
