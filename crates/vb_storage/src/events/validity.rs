#![forbid(unsafe_code)]
use super::JournalEvent;

impl JournalEvent {
    /// Returns the attempt number for this event.
    ///
    /// Events that carry attempt info return `Some(attempt)`.
    /// Events that don't carry attempt info (`RunAccepted`, `RunAdmission`,
    /// `StepSucceeded`) return `None`; these are treated as
    /// attempt 1 by the replay filtering logic (PRE-001).
    #[must_use]
    pub const fn attempt(&self) -> Option<u16> {
        match self {
            Self::RunContinuation { carrier } => Some(carrier.header().actual_attempt()),
            Self::ActionScheduled { attempt, .. }
            | Self::ActionCompletedEvent { attempt, .. }
            | Self::ActionFailedEvent { attempt, .. }
            | Self::SlotWrittenEvent { attempt, .. }
            | Self::RetryTimerScheduled { attempt, .. }
            | Self::WaitScheduledEvent { attempt, .. }
            | Self::AskScheduledEvent { attempt, .. }
            | Self::AskAnsweredEvent { attempt, .. }
            | Self::WaitResolvedEvent { attempt, .. }
            | Self::RetryScheduledEvent { attempt, .. }
            | Self::StepStarted { attempt, .. }
            | Self::StepFailed { attempt, .. }
            | Self::RunCancelled { attempt, .. }
            | Self::RunKilled { attempt, .. }
            | Self::RunFinished { attempt, .. }
            | Self::RunFailedEvent { attempt, .. }
            | Self::RetryCheckpoint { attempt, .. }
            | Self::AskTimedOutEvent { attempt, .. } => Some(*attempt),
            Self::ActionScheduledTicket { ticket, .. }
            | Self::ActionCompletedEnvelope { ticket, .. }
            | Self::ActionAbandoned { ticket, .. } => Some(ticket.run_attempt),
            Self::RunAccepted { .. }
            | Self::RunAdmission { .. }
            | Self::RunAdmissionBudget { .. }
            | Self::StepSucceeded { .. }
            | Self::RunResumed { .. }
            | Self::RunRetried { .. }
            | Self::RunAnswered { .. }
            | Self::PolicyDecisionEvent { .. }
            | Self::GateDecisionEvent { .. }
            | Self::GateOpenedEvent { .. }
            | Self::CompatibilityDecisionEvent { .. }
            | Self::TenantAdmissionEvent { .. }
            | Self::RunBudgetOriginEvent { .. }
            | Self::GateOpenedBoundEvent { .. }
            | Self::GateDecisionBoundEvent { .. } => None,
        }
    }

    /// Returns true if this event passes basic structural validity checks.
    ///
    /// A valid event has:
    /// - A non-zero run identifier (zero is the null/placeholder value)
    /// - A sequence number within reasonable bounds (not u64::MAX)
    /// - Attempt numbers, when present, are non-zero (zero is ambiguous in replay)
    ///
    /// Note: This does NOT validate cryptographic digests or semantic consistency.
    /// Those are enforced by the codec round-trip and replay validation.
    #[must_use]
    pub const fn is_valid(&self) -> bool {
        // RunId(0) is the zero/placeholder value - valid events must have a real run
        if self.run_id().get() == 0 {
            return false;
        }
        // Sequence must not be at the max value (overflow sentinel)
        if self.seq().get() == u64::MAX {
            return false;
        }
        // Attempt numbers must be non-zero when present (zero is ambiguous)
        match self {
            Self::RunContinuation { carrier } => carrier.header().actual_attempt() != 0,
            Self::ActionScheduled { attempt, .. }
            | Self::ActionCompletedEvent { attempt, .. }
            | Self::ActionFailedEvent { attempt, .. }
            | Self::SlotWrittenEvent { attempt, .. }
            | Self::RetryTimerScheduled { attempt, .. }
            | Self::WaitScheduledEvent { attempt, .. }
            | Self::AskScheduledEvent { attempt, .. }
            | Self::AskAnsweredEvent { attempt, .. }
            | Self::WaitResolvedEvent { attempt, .. }
            | Self::RetryScheduledEvent { attempt, .. }
            | Self::StepStarted { attempt, .. }
            | Self::StepFailed { attempt, .. }
            | Self::RunCancelled { attempt, .. }
            | Self::RunKilled { attempt, .. }
            | Self::RunFinished { attempt, .. }
            | Self::RunFailedEvent { attempt, .. }
            | Self::RetryCheckpoint { attempt, .. }
            | Self::AskTimedOutEvent { attempt, .. } => *attempt != 0,
            Self::ActionScheduledTicket { ticket, .. }
            | Self::ActionCompletedEnvelope { ticket, .. }
            | Self::ActionAbandoned { ticket, .. } => {
                ticket.attempt != 0 && ticket.run_attempt != 0
            }
            Self::RunAccepted { .. }
            | Self::RunAdmission { .. }
            | Self::RunAdmissionBudget { .. }
            | Self::StepSucceeded { .. }
            | Self::RunResumed { .. }
            | Self::RunRetried { .. }
            | Self::RunAnswered { .. }
            | Self::PolicyDecisionEvent { .. }
            | Self::GateDecisionEvent { .. }
            | Self::GateOpenedEvent { .. }
            | Self::GateOpenedBoundEvent { .. }
            | Self::GateDecisionBoundEvent { .. } => true,
            Self::CompatibilityDecisionEvent { .. }
            | Self::TenantAdmissionEvent { .. }
            | Self::RunBudgetOriginEvent { .. } => true,
        }
    }
}
