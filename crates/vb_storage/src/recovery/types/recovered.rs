#![forbid(unsafe_code)]

use vb_core::{ActionId, SlotIdx, SlotValue, StepIdx, Taint};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum RecoveredStepState {
    Running,
    Succeeded,
    Failed,
    Waiting,
    Asking,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecoveredStepEntry {
    pub step: StepIdx,
    pub state: RecoveredStepState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecoveredSlotEntry {
    pub slot: SlotIdx,
    pub value: SlotValue,
    pub taint: Taint,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecoveredPendingAction {
    pub step: StepIdx,
    pub action: ActionId,
}
