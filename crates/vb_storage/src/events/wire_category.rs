#![forbid(unsafe_code)]

use crate::RecordKind;

pub(super) use crate::event_route::JournalRecordCategory;

pub(super) fn journal_record_category(kind: RecordKind) -> Option<JournalRecordCategory> {
    crate::event_route::route(
        kind == RecordKind::RunContinuation,
        is_run_record(kind),
        is_step_record(kind),
        is_action_record(kind),
        is_wait_or_ask_record(kind),
        is_policy_record(kind),
        is_compat_record(kind),
    )
}

fn is_run_record(kind: RecordKind) -> bool {
    matches!(
        kind,
        RecordKind::RunAccepted
            | RecordKind::RunAdmission
            | RecordKind::RunAdmissionBudget
            | RecordKind::TenantAdmission
            | RecordKind::RunBudgetOrigin
            | RecordKind::RunAdmissionBound
            | RecordKind::RunAdmissionPinned
            | RecordKind::RunAdmissionBoundPinned
            | RecordKind::RetryCheckpoint
            | RecordKind::RunCancelled
            | RecordKind::RunKilled
            | RecordKind::RunFinished
            | RecordKind::RunFailed
            | RecordKind::RunResumed
            | RecordKind::RunRetried
            | RecordKind::RunAnswered
    )
}

fn is_step_record(kind: RecordKind) -> bool {
    matches!(
        kind,
        RecordKind::StepStarted
            | RecordKind::StepSucceeded
            | RecordKind::StepFailed
            | RecordKind::SlotWritten
    )
}

fn is_action_record(kind: RecordKind) -> bool {
    matches!(
        kind,
        RecordKind::ActionScheduled
            | RecordKind::ActionScheduledTicket
            | RecordKind::ActionCompleted
            | RecordKind::ActionCompletedEnvelope
            | RecordKind::ActionFailed
            | RecordKind::ActionAbandoned
    )
}

fn is_wait_or_ask_record(kind: RecordKind) -> bool {
    matches!(
        kind,
        RecordKind::RetryTimerScheduled
            | RecordKind::WaitScheduled
            | RecordKind::AskScheduled
            | RecordKind::AskAnswered
            | RecordKind::WaitResolved
            | RecordKind::RetryScheduled
            | RecordKind::AskTimedOut
            | RecordKind::SuspensionDeadline
    )
}

fn is_policy_record(kind: RecordKind) -> bool {
    matches!(
        kind,
        RecordKind::PolicyDecision
            | RecordKind::GateDecision
            | RecordKind::GateOpened
            | RecordKind::GateOpenedBound
            | RecordKind::GateDecisionBound
            | RecordKind::CapabilityGrant
    )
}

fn is_compat_record(kind: RecordKind) -> bool {
    matches!(kind, RecordKind::CompatibilityDecision)
}
