#![forbid(unsafe_code)]

use super::{
    RecoveredPendingAction, RecoveredSlotEntry, RecoveredStepEntry, RecoveryCannotResumeState,
    RecoveryFrameSeedProduct, RecoveryRuntimeSummary, UnsupportedRecoveryState,
};
use vb_core::StepIdx;

impl PartialEq<RecoveryFrameSeedProduct> for RecoveryFrameSeed {
    fn eq(&self, other: &RecoveryFrameSeedProduct) -> bool {
        self == other.seed()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryFrameSeed {
    pub summary: RecoveryRuntimeSummary,
    pub first_step: StepIdx,
    pub step_count: u16,
    pub slot_count: u16,
    pub pc: StepIdx,
    pub steps: Vec<RecoveredStepEntry>,
    pub slots: Vec<RecoveredSlotEntry>,
    pub pending_actions: Vec<RecoveredPendingAction>,
    pub unsupported: UnsupportedRecoveryState,
}

impl RecoveryFrameSeed {
    #[must_use]
    pub fn cannot_resume_state(&self) -> RecoveryCannotResumeState {
        RecoveryCannotResumeState::from_seed(self)
    }

    #[must_use]
    pub fn is_resumable(&self) -> bool {
        self.cannot_resume_state().is_resumable()
    }
}
