#[path = "../../crates/vb_core/src/frame/transition.rs"]
pub mod transition;

use self::transition::StepState;
use vstd::prelude::*;

verus! {

pub open spec fn allowed(old: StepState, requested: StepState) -> bool {
    old == requested || match requested {
        StepState::Pending => old == StepState::Succeeded,
        StepState::Running => old == StepState::Pending || old == StepState::Waiting || old
            == StepState::Asking,
        StepState::Waiting | StepState::Asking => old == StepState::Running,
        StepState::Succeeded | StepState::Failed | StepState::Skipped | StepState::Cancelled => {
            old == StepState::Pending || old == StepState::Running
        },
    }
}

pub proof fn ordinary_marks(old: StepState, requested: StepState)
    ensures
        allowed(old, old),
        old == StepState::Succeeded ==> (allowed(old, requested) <==> requested == old || requested
            == StepState::Pending),
        old == StepState::Failed || old == StepState::Skipped || old == StepState::Cancelled ==> (
        allowed(old, requested) <==> requested == old),
        old == StepState::Waiting || old == StepState::Asking ==> (allowed(old, requested)
            <==> requested == old || requested == StepState::Running),
{
}

pub exec fn checked_mark(state: StepState, requested: StepState) -> (out: (bool, StepState))
    ensures
        out.0 == allowed(state, requested),
        out.1 == (if allowed(state, requested) {
            requested
        } else {
            state
        }),
{
    let mut cell = state;
    let accepted = transition::mark(&mut cell, requested);
    (accepted, cell)
}

} // verus!
