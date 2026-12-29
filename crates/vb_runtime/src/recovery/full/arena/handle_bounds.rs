#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// None denotes an ID that cannot be represented as a host index.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy)]
pub(super) enum Value {
    Inline,
    Symbol,
    List(Option<usize>),
    Object(Option<usize>),
    Blob(Option<usize>),
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (value is List || value is Object || value is Blob),
))]
pub(super) fn requires_store(value: Value) -> bool {
    !matches!(value, Value::Inline | Value::Symbol)
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == match value {
        Value::List(i) => i.is_some() && i.unwrap() < lists,
        Value::Object(i) => i.is_some() && i.unwrap() < objects,
        Value::Blob(i) => i.is_some() && i.unwrap() < blobs,
        _ => true,
    },
))]
pub(super) fn resolves(value: Value, lists: usize, objects: usize, blobs: usize) -> bool {
    match value {
        Value::List(Some(i)) => i < lists,
        Value::Object(Some(i)) => i < objects,
        Value::Blob(Some(i)) => i < blobs,
        Value::List(None) | Value::Object(None) | Value::Blob(None) => false,
        _ => true,
    }
}
