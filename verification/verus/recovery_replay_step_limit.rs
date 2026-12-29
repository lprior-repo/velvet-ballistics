#[path = "../../crates/vb_storage/src/recovery/complete_scalar/driver/events/recovery_replay_step_limit.rs"]
mod recovery_replay_step_limit;
#[path = "../../crates/vb_core/src/engine/operand_policy.rs"]
mod operand_policy;

use vstd::prelude::*;

verus! {
// Ordinary waits reaching apply_wait_event. Slot access and handler success
// are inputs, not proofs of the frame mutations or the retry-fence exception.
fn wait_row(schedule: bool, until: bool, readable: bool, integer: bool, float: bool,
            handler_ok: bool, charged: u64, maximum: u64) -> (accepted: bool)
    ensures accepted == (handler_ok && charged <= maximum &&
        (schedule && until ==> readable && (integer || float))),
{
    if schedule && until {
        if !readable || !operand_policy::numeric(integer, float) { return false; }
    }
    handler_ok && recovery_replay_step_limit::within(charged, maximum)
}

// A rewind can lower the charge. Checking only the last row would be unsound.
fn trace(charges: &Vec<u64>, maximum: u64) -> (first: usize)
    ensures
        first <= charges@.len(),
        forall|k: int| 0 <= k < first ==> #[trigger] charges@[k] <= maximum,
        first < charges@.len() ==> charges@[first as int] > maximum,
        first == charges@.len() <==> forall|k: int| 0 <= k < charges@.len() ==> #[trigger] charges@[k] <= maximum,
{
    let mut i = 0usize;
    while i < charges.len()
        invariant i <= charges@.len(), forall|k: int| 0 <= k < i ==> #[trigger] charges@[k] <= maximum,
        decreases charges.len() - i,
    {
        if !recovery_replay_step_limit::within(charges[i], maximum) { return i; }
        i += 1;
    }
    i
}
} // verus!
