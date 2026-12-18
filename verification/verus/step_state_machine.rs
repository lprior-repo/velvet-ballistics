mod frame_marks;
pub use frame_marks::transition as frame;

mod value {
    pub type SlotValue = u128;
    pub type Taint = u8;
}

#[path = "../../crates/vb_core/src/engine/signals/outcome.rs"]
mod outcome;

use frame::StepState;
use outcome::EngineSignal;
use vstd::prelude::*;

verus! {

pub open spec fn requested(signal: EngineSignal) -> Option<StepState> {
    match signal {
        EngineSignal::Continue | EngineSignal::Finished(_, _) => Some(StepState::Succeeded),
        EngineSignal::AwaitingAction | EngineSignal::StepBudgetExhausted => None,
        EngineSignal::ActionFailureUnhandled => Some(StepState::Failed),
        EngineSignal::AwaitingWait => Some(StepState::Waiting),
        EngineSignal::AwaitingAsk => Some(StepState::Asking),
    }
}

pub fn apply_signal(signal: &EngineSignal) -> (out: StepState)
    ensures
        out == match requested(*signal) { Some(next) => next, None => StepState::Running },
        out != StepState::Pending,
        out == StepState::Asking <==> *signal == EngineSignal::AwaitingAsk,
        out == StepState::Waiting <==> *signal == EngineSignal::AwaitingWait,
        out == StepState::Failed <==> *signal == EngineSignal::ActionFailureUnhandled,
{
    match outcome::requested_mark(signal) {
        None => StepState::Running,
        Some(next) => {
            let (ok, state) = frame_marks::checked_mark(StepState::Running, next);
            assert(ok);
            state
        },
    }
}

}
