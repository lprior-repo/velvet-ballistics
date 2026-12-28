#[path = "../../crates/vb_runtime/src/shard/fencing_kernel.rs"]
mod fencing_kernel;

use vstd::prelude::*;

verus! {

/// Exactly the fence after the counter, and none only when there is no such fence.
pub fn next_fence_is_exact(highest: u64) -> (out: Option<u64>)
    ensures
        out.is_some() <==> highest < u64::MAX,
        forall|next: u64| out == Some(next) <==> next == highest + 1,
{
    fencing_kernel::next_fence(highest)
}

/// A recovered counter mints above every fence it has seen, wherever it saw it.
pub fn recovered_fence_exceeds_both(counter: u64, journaled: u64) -> (out: Option<u64>)
    ensures
        out.is_none() <==> (counter == u64::MAX || journaled == u64::MAX),
        out.is_some() ==> out.unwrap() > counter && out.unwrap() > journaled,
        out.is_some() ==> (out.unwrap() == counter + 1 || out.unwrap() == journaled + 1),
{
    fencing_kernel::next_fence(fencing_kernel::restored_counter(counter, journaled))
}

/// Restoring the same fence twice changes nothing.
pub fn restoring_is_idempotent(counter: u64, journaled: u64) -> (out: bool)
    ensures
        out,
{
    let once = fencing_kernel::restored_counter(counter, journaled);
    fencing_kernel::restored_counter(once, journaled) == once
}

/// Once a run has its next fence, a completion under any earlier fence is
/// refused, also after the counter was restored from the journal.
pub fn earlier_fences_are_refused(counter: u64, journaled: u64, old: u64) -> (out: bool)
    requires 0 < old, old <= counter || old <= journaled,
    ensures !out || counter == u64::MAX || journaled == u64::MAX,
{
    match fencing_kernel::next_fence(fencing_kernel::restored_counter(counter, journaled)) {
        Some(latest) => {
            assert(old < latest);
            fencing_kernel::may_act(Some(latest), old) || !fencing_kernel::may_act(Some(latest), latest)
        },
        None => false,
    }
}

}
