#![forbid(unsafe_code)]
use super::JournalEvent;

impl JournalEvent {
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
            | Self::SuspensionDeadlineEvent { attempt, .. }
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

    #[must_use]
    pub const fn is_valid(&self) -> bool {
        crate::event_parity::valid_event(
            self.run_id().get(),
            self.seq().get(),
            self.has_valid_attempt(),
        )
    }

    pub(crate) const fn has_valid_attempt(&self) -> bool {
        match self {
            Self::RunContinuation { carrier } => carrier.header().actual_attempt() != 0,
            Self::ActionScheduled { attempt, .. }
            | Self::ActionCompletedEvent { attempt, .. }
            | Self::ActionFailedEvent { attempt, .. }
            | Self::SlotWrittenEvent { attempt, .. }
            | Self::RetryTimerScheduled { attempt, .. }
            | Self::WaitScheduledEvent { attempt, .. }
            | Self::AskScheduledEvent { attempt, .. }
            | Self::SuspensionDeadlineEvent { attempt, .. }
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
                ticket.attempt != 0
                    && ticket.run_attempt != 0
                    && ticket.run.get() == self.run_id().get()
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
