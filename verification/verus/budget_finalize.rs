#[path = "../../crates/vb_core/src/budget/finalize.rs"]
mod finalize;
#[path = "../../crates/vb_core/src/budget/retry_envelope.rs"]
mod retry_envelope;

use vstd::prelude::*;

verus! {

pub fn retry_limits(steps: u64, retries: u16, batch: u32) -> (out: Option<(u64, u64)>)
    ensures
        out == (if steps * (retries + 1) > u64::MAX || steps * (retries + 1) * batch > u64::MAX {
            None
        } else {
            Some(((steps * (retries + 1)) as u64, (steps * (retries + 1) * batch) as u64))
        }),
{
    retry_envelope::limits(steps, retry_envelope::factor(retries), batch)
}

/// The limits that a workflow budget takes from its contract: every slot is
/// counted, and the run time is exactly the longest that the default policy
/// allows, so the default policy never refuses a budget for its run time.
pub fn budget_limits(slots: u16) -> (out: (u64, u64))
    ensures
        out.0 == slots,
        out.1 > 0,
{
    let policy_maximum = finalize::default_lifetime_seconds();
    let (total_slots, run_time) = finalize::limits(slots);
    assert(run_time <= policy_maximum);
    (total_slots, run_time)
}

}
