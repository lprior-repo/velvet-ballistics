#![forbid(unsafe_code)]

use vb_storage::events::JournalEvent;

pub(super) fn events_differ(a: &JournalEvent, b: &JournalEvent) -> bool {
    if let (
        JournalEvent::RunCancelled {
            attempt: a_attempt,
            reason: a_reason,
            ..
        },
        JournalEvent::RunCancelled {
            attempt: b_attempt,
            reason: b_reason,
            ..
        },
    ) = (a, b)
    {
        return a_attempt != b_attempt || a_reason != b_reason;
    }
    if let (
        JournalEvent::RunKilled {
            attempt: a_attempt, ..
        },
        JournalEvent::RunKilled {
            attempt: b_attempt, ..
        },
    ) = (a, b)
    {
        return a_attempt != b_attempt;
    }
    if let (
        JournalEvent::RunFinished {
            result: a_result,
            attempt: a_attempt,
            ..
        },
        JournalEvent::RunFinished {
            result: b_result,
            attempt: b_attempt,
            ..
        },
    ) = (a, b)
    {
        return a_result != b_result || a_attempt != b_attempt;
    }
    if let (
        JournalEvent::PolicyDecisionEvent {
            decision: a_decision,
            ..
        },
        JournalEvent::PolicyDecisionEvent {
            decision: b_decision,
            ..
        },
    ) = (a, b)
    {
        return a_decision != b_decision;
    }
    if let (
        JournalEvent::RunFailedEvent {
            attempt: a_attempt, ..
        },
        JournalEvent::RunFailedEvent {
            attempt: b_attempt, ..
        },
    ) = (a, b)
    {
        return a_attempt != b_attempt;
    }
    false
}
