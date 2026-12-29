#[path = "../../crates/vb_runtime/src/runtime/recovery_product/attempts/recovery_pending_capacity.rs"]
mod recovery_pending_capacity;

use recovery_pending_capacity::Source;
use vstd::prelude::*;

verus! {

/// No two different ticket capacities can both resume under the same source.
/// A signed slot cannot authorize an alias through narrowing or wraparound.
fn unique_capacity(first: u16, second: u16, source: Source) -> (out: bool)
    ensures out,
{
    let a = recovery_pending_capacity::permits(first, source);
    let b = recovery_pending_capacity::permits(second, source);
    !a || !b || first == second
}

/// An explicit retry slot has the effect of an inline policy only for a
/// positive representable value, unlike an already compiled maximum.
fn slot_equivalence(capacity: u16, maximum: u16) -> (out: bool)
    ensures out,
{
    let inline = recovery_pending_capacity::permits(capacity, Source::Inline(maximum));
    let dynamic = recovery_pending_capacity::permits(capacity, Source::Slot(maximum as i64));
    dynamic == (maximum != 0 && inline)
}

}
