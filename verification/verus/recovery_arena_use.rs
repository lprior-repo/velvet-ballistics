#[path = "../../crates/vb_runtime/src/recovery/full/arena/handle_bounds.rs"]
mod handle_bounds;

use handle_bounds::Value;
use vstd::prelude::*;

verus! {
// One element of the recovery filter, with no store or three independent lengths.
fn accepted(value: Value, store: Option<(usize, usize, usize)>) -> (ok: bool)
    ensures
        ok == match value {
            Value::List(Some(i)) => store.is_some() && i < store.unwrap().0,
            Value::Object(Some(i)) => store.is_some() && i < store.unwrap().1,
            Value::Blob(Some(i)) => store.is_some() && i < store.unwrap().2,
            Value::List(None) | Value::Object(None) | Value::Blob(None) => false,
            _ => true,
        },
{
    if !handle_bounds::requires_store(value) { return true; }
    match store {
        Some((l, o, b)) => handle_bounds::resolves(value, l, o, b),
        None => false,
    }
}
}
