#[path = "../../crates/vb_runtime/src/runtime/retry_recovery/validation/reschedule_kernel.rs"]
mod reschedule_kernel;

use reschedule_kernel::Authority;
use vstd::prelude::*;

verus! {

/// Looks back from the failure. The schedule that is found is the newest one of
/// the step: none lies between it and the failure. `rows` holds the step that
/// each row schedules, if it schedules one.
fn newest(rows: &[Option<u16>], failure: usize, step: u16) -> (out: Option<usize>)
    requires failure <= rows@.len(),
    ensures match out {
        Some(at) => at < failure && rows@[at as int] == Some(step)
            && forall|j: int| at < j < failure ==> #[trigger] rows@[j] != Some(step),
        None => forall|j: int| 0 <= j < failure ==> #[trigger] rows@[j] != Some(step),
    },
{
    let mut i = failure;
    while i > 0
        invariant
            i <= failure <= rows@.len(),
            forall|j: int| i <= j < failure ==> #[trigger] rows@[j] != Some(step),
        decreases i,
    {
        i -= 1;
        if reschedule_kernel::schedules(rows[i], step) {
            return Some(i);
        }
    }
    None
}

/// Any number of timers, one behind the other, each granting the attempt after
/// the one that failed. The last ticket still has the capacity and the key of
/// the first, and one attempt more for each timer.
fn reschedule(first: Authority, tickets: &[Authority]) -> (out: Option<Authority>)
    ensures out matches Some(last) ==> last.capacity == first.capacity && last.key == first.key
        && last.attempt == first.attempt + tickets@.len(),
{
    let mut failed = first;
    let mut i: usize = 0;
    while i < tickets.len()
        invariant
            i <= tickets@.len(), failed.capacity == first.capacity, failed.key == first.key,
            failed.attempt == first.attempt + i,
        decreases tickets@.len() - i,
    {
        let granted = failed.attempt.checked_add(1)?;
        if !reschedule_kernel::carries_on(failed, tickets[i], granted) {
            return None;
        }
        failed = tickets[i];
        i += 1;
    }
    Some(failed)
}

}
