#[path = "../../crates/vb_storage/src/recovery/complete_scalar/scalar_need.rs"]
mod scalar_need;

use scalar_need::Decision;
use vstd::prelude::*;

verus! {

// Facts come from the pinned caller. This models histories that pass the
// preceding guards and whose scalar capture decoding would succeed.
fn classify(repeated: bool, actions: bool, waits: bool, cut: bool, asks: bool,
            timed: bool, first: bool, terminated: bool, seen: bool) -> (out: Decision)
    ensures
        out == if waits && !cut && (terminated || !seen) {
            Decision::Summary
        } else if repeated && actions {
            Decision::Summary
        } else if timed || !(repeated || actions || waits || cut) {
            if (asks || timed) && first { Decision::CountOnly } else { Decision::Summary }
        } else if !first {
            Decision::UnprovenAttempt
        } else {
            Decision::Required
        },
{
    let receipt = waits && !cut && scalar_need::wait_evidence(terminated, !terminated && seen);
    if !scalar_need::wait_permits(waits, cut, receipt) {
        return Decision::Summary;
    }
    let checked_first = !(repeated && actions)
        && (asks || timed || repeated || actions || waits || cut) && first;
    scalar_need::select_replay(repeated, actions, waits, cut, asks, timed, checked_first)
}

} // verus!
