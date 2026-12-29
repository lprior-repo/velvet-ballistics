#![forbid(unsafe_code)]

use vb_storage::events::JournalEvent;

mod nested;

// Each row generates one exhaustive match arm. Compare the fields before `;`
// by reference, optionally via a nested key. Only the fields after `;` are
// ignored. Adding a variant or field requires an explicit decision here.
macro_rules! compare_events {
    ($a:expr, $b:expr; $( $kind:ident { $( $field:ident $(: $key:ident)? ),* ; $($ignore:ident),* } )*) => {
        match $a {
            $(JournalEvent::$kind { $($field,)* $($ignore: _,)* } =>
                compare_events!(@diff $b, $kind { $($field $(: $key)?),* ; $($ignore),* }),)*
        }
    };
    (@diff $b:expr, $kind:ident { ; $($ignore:ident),* }) => {
        !matches!($b, JournalEvent::$kind { $($ignore: _,)* })
    };
    (@diff $b:expr, $kind:ident { $( $field:ident $(: $key:ident)? ),+ ; $($ignore:ident),* }) => {{
        let left = ($(compare_events!(@field $field $($key)?),)+);
        let JournalEvent::$kind { $($field,)+ $($ignore: _,)* } = $b else {
            return true;
        };
        left != ($(compare_events!(@field $field $($key)?),)+)
    }};
    (@field $field:ident) => { $field };
    (@field $field:ident $key:ident) => { nested::$key($field) };
}

pub fn events_differ(a: &JournalEvent, b: &JournalEvent) -> bool {
    compare_events!(a, b;
        RetryTimerScheduled { step, attempt, timer: timer; run, seq }
        RunAccepted { workflow; run, seq }
        RunAdmission { artifact_digest, input_digest, policy_pin, granted_capabilities, policy; run, seq }
        RetryCheckpoint { attempt, step, payload_digest, payload; run, seq }
        StepStarted { step, attempt; run, seq }
        StepSucceeded { step, output; run, seq }
        StepFailed { step, attempt; run, seq }
        ActionScheduled { step, action, attempt; run, seq }
        ActionCompletedEvent { step, action, attempt; run, seq }
        ActionScheduledTicket { ticket: ticket, input, output, action_abi_digest; run, seq }
        ActionCompletedEnvelope {
            ticket: ticket, output, outcome, value, encoded_len, taint, value_digest, action_abi_digest;
            run, seq
        }
        ActionFailedEvent { step, action, attempt; run, seq }
        ActionAbandoned { ticket: ticket; run, seq }
        SlotWrittenEvent { slot, value, extra, attempt; run, seq }
        WaitScheduledEvent { step, attempt; run, seq }
        AskScheduledEvent { step, attempt; run, seq }
        AskAnsweredEvent { step, attempt; run, seq }
        WaitResolvedEvent { step, attempt; run, seq }
        RetryScheduledEvent { step, attempt; run, seq }
        RunCancelled { attempt, reason; run, seq }
        RunKilled { attempt; run, seq }
        RunFinished { result, attempt; run, seq }
        PolicyDecisionEvent { decision: policy; run, seq }
        RunFailedEvent { attempt; run, seq }
        RunResumed { ; run, seq, timestamp }
        RunRetried { ; run, seq, timestamp }
        RunAnswered { slot_idx, answer; run, seq, timestamp }
        AskTimedOutEvent { step, attempt; run, seq }
        RunContinuation { carrier: continuation; }
        GateDecisionEvent { record: record; run, seq }
        CompatibilityDecisionEvent { decision; run, seq }
        RunAdmissionBudget {
            artifact_digest, input_digest, policy_pin, granted_capabilities, policy, budget; run, seq
        }
        GateOpenedEvent { gate: gate, requester; run, seq, opened_at_ms }
        TenantAdmissionEvent { tenant, cost_units; run, seq }
        GateOpenedBoundEvent { gate: bound_gate, requester; run, seq, opened_at_ms }
        GateDecisionBoundEvent { record: bound_record; run, seq }
        RunBudgetOriginEvent { ; run, seq, started_millis }
        SuspensionDeadlineEvent { step, attempt; run, seq, schedule_seq, deadline_unix_ms }
    )
}
