//! Runtime values, their logical size and the canonical encoding `W`.
use std::collections::BTreeMap;
use std::fmt;

pub mod encoding;
pub mod pattern;
pub mod scalar;

/// A value of a Flow type. Map keys are in byte order, which is the spec's ASCII order.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Unit,
    Bool(bool),
    Int(i64),
    /// Always finite. Negative zero is stored as zero.
    Float(f64),
    /// Seconds since 1970-01-01T00:00:00Z.
    Instant(i64),
    Str(String),
    Bytes(Vec<u8>),
    List(Vec<Value>),
    Tuple(Vec<Value>),
    /// An absent optional field is not in the map.
    Record(BTreeMap<String, Value>),
    Dict(BTreeMap<String, Value>),
    None,
    Some(Box<Value>),
    Ok(Box<Value>),
    Error(Box<Value>),
    Variant(String, Box<Value>),
}

/// Earliest and latest instants admitted by the kind.
pub const MIN_INSTANT: i64 = -62_135_596_800;
pub const MAX_INSTANT: i64 = 253_402_300_799;
/// Maximum nesting of a decoded value, from the source's type-depth limit.
pub const MAX_DEPTH: usize = 16;

impl Value {
    /// Logical bytes used by `max_bytes` and all other byte limits.
    /// The result saturates only for values too large for the host to represent.
    #[must_use]
    pub fn logical_size(&self) -> u64 {
        match self {
            Self::Null | Self::Unit | Self::Bool(_) => 1,
            Self::Int(_) | Self::Float(_) | Self::Instant(_) => 8,
            Self::Str(s) => 4_u64.saturating_add(u64::try_from(s.len()).unwrap_or(u64::MAX)),
            Self::Bytes(b) => 4_u64.saturating_add(u64::try_from(b.len()).unwrap_or(u64::MAX)),
            Self::List(xs) => 4_u64.saturating_add(sum_sizes(xs)),
            Self::Tuple(xs) => sum_sizes(xs),
            Self::Record(fields) => fields
                .values()
                .map(Self::logical_size)
                .fold(0, u64::saturating_add),
            Self::Dict(entries) => entries.iter().fold(4, |total, (key, value)| {
                total
                    .saturating_add(
                        4_u64.saturating_add(u64::try_from(key.len()).unwrap_or(u64::MAX)),
                    )
                    .saturating_add(value.logical_size())
            }),
            Self::None => 2,
            Self::Some(v) | Self::Ok(v) | Self::Error(v) => 2_u64.saturating_add(v.logical_size()),
            Self::Variant(_, v) => 2_u64.saturating_add(v.logical_size()),
        }
    }

    /// Canonical encoding `W` from Appendix F.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.encode_into(&mut out);
        out
    }

    /// Decode exactly one canonical value, refusing trailing bytes and noncanonical forms.
    pub fn decode(bytes: &[u8]) -> Result<Self, DecodeError> {
        let mut input = Input { bytes, at: 0 };
        let value = input.value(0)?;
        if input.at == bytes.len() {
            Ok(value)
        } else {
            Err(DecodeError::TrailingBytes)
        }
    }

    /// Length of `W`, without allocating the encoding.
    #[must_use]
    pub fn encoded_len(&self) -> u64 {
        let fixed = |n: u64| 1_u64.saturating_add(n);
        match self {
            Self::Null | Self::Unit | Self::Bool(_) | Self::None => 1,
            Self::Int(_) | Self::Float(_) | Self::Instant(_) => 9,
            Self::Str(s) => fixed(4_u64.saturating_add(u64::try_from(s.len()).unwrap_or(u64::MAX))),
            Self::Bytes(b) => {
                fixed(4_u64.saturating_add(u64::try_from(b.len()).unwrap_or(u64::MAX)))
            }
            Self::List(xs) | Self::Tuple(xs) => fixed(4_u64.saturating_add(encoded_sum(xs))),
            Self::Record(fields) => fields.iter().fold(5, |total, (name, value)| {
                total
                    .saturating_add(encoded_string(name))
                    .saturating_add(value.encoded_len())
            }),
            Self::Dict(entries) => entries.iter().fold(5, |total, (key, value)| {
                total
                    .saturating_add(encoded_string(key))
                    .saturating_add(value.encoded_len())
            }),
            Self::Variant(name, value) => 1_u64
                .saturating_add(encoded_string(name))
                .saturating_add(value.encoded_len()),
            Self::Some(v) | Self::Ok(v) | Self::Error(v) => fixed(v.encoded_len()),
        }
    }

    fn encode_into(&self, out: &mut Vec<u8>) {
        match self {
            Self::Null => out.push(0x00),
            Self::Bool(false) => out.push(0x01),
            Self::Bool(true) => out.push(0x02),
            Self::Unit => out.push(0x03),
            Self::Int(i) => tagged_i64(out, 0x04, *i),
            Self::Float(x) => {
                out.push(0x05);
                let bits = if *x == 0.0 { 0 } else { x.to_bits() };
                out.extend_from_slice(&bits.to_be_bytes());
            }
            Self::Instant(t) => tagged_i64(out, 0x06, *t),
            Self::Str(s) => encode_string(out, s),
            Self::Bytes(b) => {
                out.push(0x08);
                push_len(out, b.len());
                out.extend_from_slice(b);
            }
            Self::List(xs) => encode_sequence(out, 0x09, xs),
            Self::Tuple(xs) => encode_sequence(out, 0x0a, xs),
            Self::Record(fields) => {
                out.push(0x0b);
                push_len(out, fields.len());
                for (name, value) in fields {
                    encode_string(out, name);
                    value.encode_into(out);
                }
            }
            Self::Variant(name, value) => {
                out.push(0x0c);
                encode_string(out, name);
                value.encode_into(out);
            }
            Self::None => out.push(0x0d),
            Self::Some(v) => encode_payload(out, 0x0e, v),
            Self::Ok(v) => encode_payload(out, 0x0f, v),
            Self::Error(v) => encode_payload(out, 0x10, v),
            Self::Dict(entries) => {
                out.push(0x12);
                push_len(out, entries.len());
                for (key, value) in entries {
                    encode_string(out, key);
                    value.encode_into(out);
                }
            }
        }
    }
}

fn sum_sizes(values: &[Value]) -> u64 {
    values
        .iter()
        .map(Value::logical_size)
        .fold(0, u64::saturating_add)
}

fn encoded_sum(values: &[Value]) -> u64 {
    values
        .iter()
        .map(Value::encoded_len)
        .fold(0, u64::saturating_add)
}

fn encoded_string(text: &str) -> u64 {
    5_u64.saturating_add(u64::try_from(text.len()).unwrap_or(u64::MAX))
}

fn tagged_i64(out: &mut Vec<u8>, tag: u8, value: i64) {
    out.push(tag);
    out.extend_from_slice(&value.to_be_bytes());
}

fn push_len(out: &mut Vec<u8>, len: usize) {
    let wide = u32::try_from(len).unwrap_or(u32::MAX);
    out.extend_from_slice(&wide.to_be_bytes());
}

fn encode_string(out: &mut Vec<u8>, text: &str) {
    out.push(0x07);
    push_len(out, text.len());
    out.extend_from_slice(text.as_bytes());
}

fn encode_sequence(out: &mut Vec<u8>, tag: u8, values: &[Value]) {
    out.push(tag);
    push_len(out, values.len());
    for value in values {
        value.encode_into(out);
    }
}

fn encode_payload(out: &mut Vec<u8>, tag: u8, value: &Value) {
    out.push(tag);
    value.encode_into(out);
}

/// Why a byte string is not one canonical `W` value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeError {
    Truncated,
    UnknownTag,
    LengthOverflow,
    TooDeep,
    NonCanonicalFloat,
    InstantOutOfRange,
    UnsortedKeys,
    DuplicateKey,
    TrailingBytes,
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid canonical value: {self:?}")
    }
}

impl std::error::Error for DecodeError {}

struct Input<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Input<'_> {
    fn take(&mut self, count: usize) -> Result<&[u8], DecodeError> {
        let end = self
            .at
            .checked_add(count)
            .ok_or(DecodeError::LengthOverflow)?;
        let part = self.bytes.get(self.at..end).ok_or(DecodeError::Truncated)?;
        self.at = end;
        Ok(part)
    }

    fn byte(&mut self) -> Result<u8, DecodeError> {
        let part = self.take(1)?;
        part.first().copied().ok_or(DecodeError::Truncated)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], DecodeError> {
        let part = self.take(N)?;
        part.try_into().map_err(|_| DecodeError::Truncated)
    }

    fn len(&mut self) -> Result<usize, DecodeError> {
        usize::try_from(u32::from_be_bytes(self.array()?)).map_err(|_| DecodeError::LengthOverflow)
    }

    fn string(&mut self) -> Result<String, DecodeError> {
        if self.byte()? != 0x07 {
            return Err(DecodeError::UnknownTag);
        }
        let len = self.len()?;
        let bytes = self.take(len)?;
        std::str::from_utf8(bytes)
            .map(str::to_owned)
            .map_err(|_| DecodeError::UnknownTag)
    }

    fn sequence(&mut self, depth: usize) -> Result<Vec<Value>, DecodeError> {
        let count = self.len()?;
        // Every item needs at least its tag. Check before allocating the vector.
        if count > self.bytes.len().saturating_sub(self.at) {
            return Err(DecodeError::Truncated);
        }
        let capacity = count.min(self.bytes.len().saturating_sub(self.at));
        let mut values = Vec::with_capacity(capacity);
        for _ in 0..count {
            values.push(self.value(depth)?);
        }
        Ok(values)
    }

    fn entries(&mut self, depth: usize) -> Result<BTreeMap<String, Value>, DecodeError> {
        let count = self.len()?;
        if count > self.bytes.len().saturating_sub(self.at).saturating_div(6) {
            return Err(DecodeError::Truncated);
        }
        let mut entries = BTreeMap::new();
        let mut previous: Option<String> = None;
        for _ in 0..count {
            let key = self.string()?;
            if previous.as_ref().is_some_and(|old| old >= &key) {
                return Err(if previous.as_ref() == Some(&key) {
                    DecodeError::DuplicateKey
                } else {
                    DecodeError::UnsortedKeys
                });
            }
            let value = self.value(depth)?;
            entries.insert(key.clone(), value);
            previous = Some(key);
        }
        Ok(entries)
    }

    fn value(&mut self, depth: usize) -> Result<Value, DecodeError> {
        if depth >= MAX_DEPTH {
            return Err(DecodeError::TooDeep);
        }
        let next = depth.checked_add(1).ok_or(DecodeError::TooDeep)?;
        match self.byte()? {
            0x00 => Ok(Value::Null),
            0x01 => Ok(Value::Bool(false)),
            0x02 => Ok(Value::Bool(true)),
            0x03 => Ok(Value::Unit),
            0x04 => Ok(Value::Int(i64::from_be_bytes(self.array()?))),
            0x05 => {
                let value = f64::from_bits(u64::from_be_bytes(self.array()?));
                if !value.is_finite() || (value == 0.0 && value.is_sign_negative()) {
                    Err(DecodeError::NonCanonicalFloat)
                } else {
                    Ok(Value::Float(value))
                }
            }
            0x06 => {
                let value = i64::from_be_bytes(self.array()?);
                if (MIN_INSTANT..=MAX_INSTANT).contains(&value) {
                    Ok(Value::Instant(value))
                } else {
                    Err(DecodeError::InstantOutOfRange)
                }
            }
            0x07 => {
                self.at = self.at.checked_sub(1).ok_or(DecodeError::Truncated)?;
                Ok(Value::Str(self.string()?))
            }
            0x08 => {
                let len = self.len()?;
                Ok(Value::Bytes(self.take(len)?.to_vec()))
            }
            0x09 => Ok(Value::List(self.sequence(next)?)),
            0x0a => Ok(Value::Tuple(self.sequence(next)?)),
            0x0b => Ok(Value::Record(self.entries(next)?)),
            0x0c => Ok(Value::Variant(self.string()?, Box::new(self.value(next)?))),
            0x0d => Ok(Value::None),
            0x0e => Ok(Value::Some(Box::new(self.value(next)?))),
            0x0f => Ok(Value::Ok(Box::new(self.value(next)?))),
            0x10 => Ok(Value::Error(Box::new(self.value(next)?))),
            0x12 => Ok(Value::Dict(self.entries(next)?)),
            _ => Err(DecodeError::UnknownTag),
        }
    }
}

#[cfg(test)]
mod tests;
