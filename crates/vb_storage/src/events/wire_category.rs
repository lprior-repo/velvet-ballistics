#![forbid(unsafe_code)]

use crate::RecordKind;

#[derive(Clone, Copy)]
pub(super) enum JournalRecordCategory {
    Run,
    Step,
    Action,
    WaitAsk,
    Policy,
    Compat,
    Continuation,
}

pub(super) fn journal_record_category(kind: RecordKind) -> Option<JournalRecordCategory> {
    if kind == RecordKind::RunContinuation {
        Some(JournalRecordCategory::Continuation)
    } else if is_run_record(kind) {
        Some(JournalRecordCategory::Run)
    } else if is_step_record(kind) {
        Some(JournalRecordCategory::Step)
    } else if is_action_record(kind) {
        Some(JournalRecordCategory::Action)
    } else if is_wait_or_ask_record(kind) {
        Some(JournalRecordCategory::WaitAsk)
    } else if is_policy_record(kind) {
        Some(JournalRecordCategory::Policy)
    } else if is_compat_record(kind) {
        Some(JournalRecordCategory::Compat)
    } else {
        None
    }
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
