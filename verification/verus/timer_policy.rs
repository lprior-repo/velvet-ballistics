#[path = "../../crates/vb_runtime/src/runtime/retry_recovery/validation/timer_policy.rs"]
mod timer_policy;

use timer_policy::Schedule;
use vstd::prelude::*;

verus! {

/// An unrepresentable policy deadline never wraps into a permitted schedule.
fn deadline_fits(s: Schedule, limit: u16, delay: u64, seq: u64, planned: Option<u16>) -> (ok: bool)
    ensures ok ==> s.start + delay <= u64::MAX && s.next <= s.capacity,
{
    timer_policy::permitted(s, limit, delay, seq, planned)
}

}
