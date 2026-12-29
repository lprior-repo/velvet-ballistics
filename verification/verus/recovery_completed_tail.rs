#[path = "../../crates/vb_runtime/src/recovery/full/completed_continuation/recovery_completed_tail.rs"]
mod recovery_completed_tail;

use recovery_completed_tail::{Completion, Target};
use vstd::prelude::*;

verus! {
// The pinned caller projects the last moving journal row and its workflow node.
fn exact_tail<T>(row: Completion, target: Target, step: T) -> (out: Option<T>)
    ensures
        out.is_some() <==> match target {
            Target::Ask => row == Completion::Succeeded,
            Target::WaitUntil => row == Completion::Resolved,
            Target::WaitEvent(timed) => timed && row == Completion::Resolved,
            Target::Do => row == Completion::Envelope,
            Target::Other => false,
        },
        out.is_some() ==> out == Some(step),
{
    recovery_completed_tail::select(row, target, step)
}
} // verus!
