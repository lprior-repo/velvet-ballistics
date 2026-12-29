// Arithmetic projection of Reserve, Refuse and Debit in ShardReservations.tla.
// Usage and requested cost are one u64 dimension. The same arithmetic applies
// to executable steps and to run count with a request of one. The production
// helpers are verified below for arbitrary input and error values. This model
// does not verify field selection, owner identity, persistence or publication
// of the aggregate ledger by the runtime.
#[path = "../../crates/vb_core/src/budget/dimension.rs"]
mod dimension;

use vstd::prelude::*;

verus! {

// Return whether a reservation was accepted and the resulting usage.
// The caller publishes no change on overflow or excess demand.
exec fn reserve(current: u64, requested: u64, limit: u64) -> (out: (bool, u64))
    ensures
        out.0 == (current + requested <= limit),
        out.0 ==> out.1 == current + requested && out.1 <= limit,
        !out.0 ==> out.1 == current,
{
    match dimension::add_dim(current, requested, ()) {
        Ok(total) if dimension::fits(total, limit) => (true, total),
        _ => (false, current),
    }
}

// For every admitted request, releasing exactly that amount restores the
// prior usage. A refusal requires no debit, even for overflowing requests.
exec fn reserve_and_release(current: u64, requested: u64, limit: u64) -> (out: Result<u64, ()>)
    ensures
        out == Ok::<u64, ()>(current),
{
    let (accepted, total) = reserve(current, requested, limit);
    if accepted {
        dimension::sub_dim(total, requested, ())
    } else {
        Ok(total)
    }
}

} // verus!
