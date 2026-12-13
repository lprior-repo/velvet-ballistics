use super::error::ActionFailure;
use super::ticket::ActionTicket;
use crate::ids::{ActionId, StepIdx};
use core::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionFailureReport {
    pub step: StepIdx,
    pub action: ActionId,
    pub failure: ActionFailure,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActionResumeReport {
    pub rejection: ActionResumeRejection,
    pub ticket: ActionTicket,
}

impl ActionResumeReport {
    #[must_use]
    pub const fn new(rejection: ActionResumeRejection, ticket: ActionTicket) -> Self {
        Self { rejection, ticket }
    }
}

impl fmt::Display for ActionResumeReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} for ticket {:?}", self.rejection, self.ticket)
    }
}

impl ActionFailureReport {
    #[must_use]
    pub const fn new(step: StepIdx, action: ActionId, failure: ActionFailure) -> Self {
        Self {
            step,
            action,
            failure,
        }
    }
}

impl fmt::Display for ActionFailureReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "action {:?} failed at step {:?}: {:?}",
            self.action, self.step, self.failure.code
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ActionResumeRejection {
    RunMismatch,
    StepNotCurrentPc,
    StepNotRunning,
    ActionMismatch,
    NonDoNode,
    OutputMismatch,
    AttemptZero,
    CapacityZero,
    AttemptExceedsCapacity,
    IdempotencyKeyMismatch,
    EncodedPayloadLenMismatch,
    EncodedPayloadTooLarge,
    ContractMismatch,
    ContractOutputUndeclared,
}

impl ActionResumeRejection {
    #[must_use]
    pub const fn reason(self) -> &'static str {
        match self {
            Self::RunMismatch => "action_resume_run_mismatch",
            Self::StepNotCurrentPc => "action_resume_step_not_current_pc",
            Self::StepNotRunning => "action_resume_step_not_running",
            Self::ActionMismatch => "action_resume_action_mismatch",
            Self::NonDoNode => "action_resume_non_do_node",
            Self::OutputMismatch => "action_resume_output_mismatch",
            Self::AttemptZero => "action_resume_attempt_zero",
            Self::CapacityZero => "action_resume_capacity_zero",
            Self::AttemptExceedsCapacity => "action_resume_attempt_exceeds_capacity",
            Self::IdempotencyKeyMismatch => "action_resume_idempotency_key_mismatch",
            Self::EncodedPayloadLenMismatch => "action_resume_encoded_payload_len_mismatch",
            Self::EncodedPayloadTooLarge => "action_resume_encoded_payload_too_large",
            Self::ContractMismatch => "action_resume_contract_mismatch",
            Self::ContractOutputUndeclared => "action_resume_contract_output_undeclared",
        }
    }
}

impl fmt::Display for ActionResumeRejection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.reason())
    }
}
