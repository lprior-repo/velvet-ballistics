#[path = "../../crates/vb_storage/src/recovery/hydrate/classify/recovery_hydration_refusal.rs"]
mod recovery_hydration_refusal;
#[path = "../../crates/vb_storage/src/recovery/types/unsupported.rs"]
mod unsupported;
#[path = "../../crates/vb_storage/src/recovery/types/cannot_resume_reason.rs"]
mod cannot_resume_reason;

use unsupported::RecoveryCannotResumeState;
use vstd::prelude::*;

verus! {

// Resolution is supplied by the tracker. Either kind of resolution must
// return the exact key, including when both forms of evidence are present.
fn action_evidence<A, S>(completed: bool, failed: bool, action: A, step: S)
    -> (out: Result<(), (A, S)>)
    ensures
        out.is_ok() == (!completed && !failed),
        (completed || failed) ==> out == Err::<(), _>((action, step)),
{
    recovery_hydration_refusal::check_action(completed || failed, action, step)
}

// A rejected run retains the entire state used by the priority selector,
// not merely an indication that some component was missing.
fn resume_evidence<R>(run: R, state: RecoveryCannotResumeState)
    -> (out: (Result<(), (R, RecoveryCannotResumeState)>, Option<cannot_resume_reason::CannotResumeClass>))
    ensures
        out.0.is_ok() == (out.1 is None),
        out.0.is_err() ==> out.0 == Err::<(), _>((run, state)),
{
    (recovery_hydration_refusal::check_resume(run, state), state.priority_class())
}

} // verus!
