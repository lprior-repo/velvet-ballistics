//! Runtime values. The `value` lane adds logical size and the encoding `W` (Appendix F).
use std::collections::BTreeMap;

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
