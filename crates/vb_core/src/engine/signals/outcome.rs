use crate::frame::StepState;
use crate::value::{SlotValue, Taint};

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[cfg_attr(not(verus_keep_ghost), derive(Debug, Clone, PartialEq, Eq))]
#[non_exhaustive]
pub enum EngineSignal {
    Continue,
    Finished(SlotValue, Taint),
    StepBudgetExhausted,
    AwaitingAction,
    ActionFailureUnhandled,
    AwaitingWait,
    AwaitingAsk,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == super::requested(*signal),
))]
pub(crate) fn requested_mark(signal: &EngineSignal) -> Option<StepState> {
    match signal {
        EngineSignal::AwaitingWait => Some(StepState::Waiting),
        EngineSignal::AwaitingAsk => Some(StepState::Asking),
        EngineSignal::AwaitingAction | EngineSignal::StepBudgetExhausted => None,
        EngineSignal::ActionFailureUnhandled => Some(StepState::Failed),
        EngineSignal::Continue | EngineSignal::Finished(_, _) => Some(StepState::Succeeded),
    }
}
