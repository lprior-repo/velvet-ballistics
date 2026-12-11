#![forbid(unsafe_code)]
use super::JournalEvent;
use crate::RecordKind;
use vb_core::RunId;

impl JournalEvent {
    /// Run identifier carried by this event.
    #[must_use]
    pub const fn run_id(&self) -> RunId {
        match self {
            Self::RunContinuation { carrier } => carrier.header().run(),
            Self::RunAccepted { run, .. }
            | Self::RunAdmission { run, .. }
            | Self::RunAdmissionBudget { run, .. }
            | Self::RetryCheckpoint { run, .. }
            | Self::StepStarted { run, .. }
            | Self::StepSucceeded { run, .. }
            | Self::StepFailed { run, .. }
            | Self::ActionScheduled { run, .. }
            | Self::ActionCompletedEvent { run, .. }
            | Self::ActionScheduledTicket { run, .. }
            | Self::ActionCompletedEnvelope { run, .. }
            | Self::ActionFailedEvent { run, .. }
            | Self::ActionAbandoned { run, .. }
            | Self::SlotWrittenEvent { run, .. }
            | Self::RetryTimerScheduled { run, .. }
            | Self::WaitScheduledEvent { run, .. }
            | Self::AskScheduledEvent { run, .. }
            | Self::AskAnsweredEvent { run, .. }
            | Self::WaitResolvedEvent { run, .. }
            | Self::RetryScheduledEvent { run, .. }
            | Self::RunCancelled { run, .. }
            | Self::RunKilled { run, .. }
            | Self::RunFinished { run, .. }
            | Self::RunFailedEvent { run, .. }
            | Self::RunResumed { run, .. }
            | Self::RunRetried { run, .. }
            | Self::RunAnswered { run, .. }
            | Self::AskTimedOutEvent { run, .. }
            | Self::PolicyDecisionEvent { run, .. }
            | Self::GateDecisionEvent { run, .. }
            | Self::GateOpenedEvent { run, .. }
            | Self::CompatibilityDecisionEvent { run, .. }
            | Self::TenantAdmissionEvent { run, .. }
            | Self::RunBudgetOriginEvent { run, .. }
            | Self::GateOpenedBoundEvent { run, .. }
            | Self::GateDecisionBoundEvent { run, .. } => *run,
        }
    }
    /// Event sequence carried by this event.
    ///
    /// Lifecycle events (RunResumed, RunRetried, RunAnswered) now carry sequence numbers
    /// to enable deduplication and ordering in the journal.
    #[must_use]
    pub const fn seq(&self) -> crate::EventSeq {
        match self {
            Self::RunContinuation { carrier } => carrier.header().own_seq(),
            Self::RunAccepted { seq, .. }
            | Self::RunAdmission { seq, .. }
            | Self::RunAdmissionBudget { seq, .. }
            | Self::RetryCheckpoint { seq, .. }
            | Self::StepStarted { seq, .. }
            | Self::StepSucceeded { seq, .. }
            | Self::StepFailed { seq, .. }
            | Self::ActionScheduled { seq, .. }
            | Self::ActionCompletedEvent { seq, .. }
            | Self::ActionScheduledTicket { seq, .. }
            | Self::ActionCompletedEnvelope { seq, .. }
            | Self::ActionFailedEvent { seq, .. }
            | Self::ActionAbandoned { seq, .. }
            | Self::SlotWrittenEvent { seq, .. }
            | Self::RetryTimerScheduled { seq, .. }
            | Self::WaitScheduledEvent { seq, .. }
            | Self::AskScheduledEvent { seq, .. }
            | Self::AskAnsweredEvent { seq, .. }
            | Self::WaitResolvedEvent { seq, .. }
            | Self::RetryScheduledEvent { seq, .. }
            | Self::RunCancelled { seq, .. }
            | Self::RunKilled { seq, .. }
            | Self::RunFinished { seq, .. }
            | Self::RunFailedEvent { seq, .. }
            | Self::RunResumed { seq, .. }
            | Self::RunRetried { seq, .. }
            | Self::RunAnswered { seq, .. }
            | Self::AskTimedOutEvent { seq, .. }
            | Self::PolicyDecisionEvent { seq, .. }
            | Self::GateDecisionEvent { seq, .. }
            | Self::GateOpenedEvent { seq, .. }
            | Self::CompatibilityDecisionEvent { seq, .. }
            | Self::TenantAdmissionEvent { seq, .. }
            | Self::RunBudgetOriginEvent { seq, .. }
            | Self::GateOpenedBoundEvent { seq, .. }
            | Self::GateDecisionBoundEvent { seq, .. } => *seq,
        }
    }

    /// Storage record kind for this event.
    #[must_use]
    pub const fn record_kind(&self) -> RecordKind {
        match self {
            Self::RunContinuation { carrier: _ } => RecordKind::RunContinuation,
            Self::RetryTimerScheduled { .. } => RecordKind::RetryTimerScheduled,
            Self::RunAccepted { .. } => RecordKind::RunAccepted,
            Self::RunAdmission {
                input_digest: crate::RunInputBinding::LegacyUnbound,
                policy_pin: crate::RunPolicyPin::Unverified,
                ..
            } => RecordKind::RunAdmission,
            Self::RunAdmission {
                input_digest: crate::RunInputBinding::Digest(_),
                policy_pin: crate::RunPolicyPin::Unverified,
                ..
            } => RecordKind::RunAdmissionBound,
            Self::RunAdmission {
                input_digest: crate::RunInputBinding::LegacyUnbound,
                policy_pin: crate::RunPolicyPin::Pinned(_),
                ..
            } => RecordKind::RunAdmissionPinned,
            Self::RunAdmission {
                input_digest: crate::RunInputBinding::Digest(_),
                policy_pin: crate::RunPolicyPin::Pinned(_),
                ..
            } => RecordKind::RunAdmissionBoundPinned,
            Self::RetryCheckpoint { .. } => RecordKind::RetryCheckpoint,
            Self::StepStarted { .. } => RecordKind::StepStarted,
            Self::StepSucceeded { .. } => RecordKind::StepSucceeded,
            Self::StepFailed { .. } => RecordKind::StepFailed,
            Self::ActionScheduled { .. } => RecordKind::ActionScheduled,
            Self::ActionCompletedEvent { .. } => RecordKind::ActionCompleted,
            Self::ActionScheduledTicket { .. } => RecordKind::ActionScheduledTicket,
            Self::ActionCompletedEnvelope { .. } => RecordKind::ActionCompletedEnvelope,
            Self::ActionFailedEvent { .. } => RecordKind::ActionFailed,
            Self::ActionAbandoned { .. } => RecordKind::ActionAbandoned,
            Self::SlotWrittenEvent { .. } => RecordKind::SlotWritten,
            Self::WaitScheduledEvent { .. } => RecordKind::WaitScheduled,
            Self::AskScheduledEvent { .. } => RecordKind::AskScheduled,
            Self::AskAnsweredEvent { .. } => RecordKind::AskAnswered,
            Self::WaitResolvedEvent { .. } => RecordKind::WaitResolved,
            Self::RetryScheduledEvent { .. } => RecordKind::RetryScheduled,
            Self::RunCancelled { .. } => RecordKind::RunCancelled,
            Self::RunKilled { .. } => RecordKind::RunKilled,
            Self::RunFinished { .. } => RecordKind::RunFinished,
            Self::RunFailedEvent { .. } => RecordKind::RunFailed,
            Self::RunResumed { .. } => RecordKind::RunResumed,
            Self::RunRetried { .. } => RecordKind::RunRetried,
            Self::RunAnswered { .. } => RecordKind::RunAnswered,
            Self::AskTimedOutEvent { .. } => RecordKind::AskTimedOut,
            Self::PolicyDecisionEvent { .. } => RecordKind::PolicyDecision,
            Self::GateDecisionEvent { .. } => RecordKind::GateDecision,
            Self::GateOpenedEvent { .. } => RecordKind::GateOpened,
            Self::CompatibilityDecisionEvent { .. } => RecordKind::CompatibilityDecision,
            Self::RunAdmissionBudget { .. } => RecordKind::RunAdmissionBudget,
            Self::TenantAdmissionEvent { .. } => RecordKind::TenantAdmission,
            Self::GateOpenedBoundEvent { .. } => RecordKind::GateOpenedBound,
            Self::GateDecisionBoundEvent { .. } => RecordKind::GateDecisionBound,
            Self::RunBudgetOriginEvent { .. } => RecordKind::RunBudgetOrigin,
        }
    }
}
