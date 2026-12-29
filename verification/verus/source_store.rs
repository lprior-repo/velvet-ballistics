#[path = "../../crates/vb_runtime/src/recovery/full/product/source_store.rs"]
mod source_store;

use vstd::prelude::*;

verus! {
// T is the complete store, including its capacity and all symbol and value tables.
fn materialized<T>(existing: Option<T>, retry: bool, source: T) -> (after: Option<T>)
    ensures
        existing.is_some() ==> after == existing,
        retry ==> after == existing,
        existing.is_none() && !retry ==> after == Some(source),
        after.is_none() == (existing.is_none() && retry),
{
    if source_store::needs_source(existing.is_some(), retry) { Some(source) } else { existing }
}
} // verus!
