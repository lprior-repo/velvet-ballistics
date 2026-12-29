#![forbid(unsafe_code)]

use vb_storage::events::JournalEvent;

pub(super) fn events_differ(a: &JournalEvent, b: &JournalEvent) -> bool {
    if let (
        JournalEvent::RunAnswered {
            slot_idx: a_slot_idx,
            answer: a_answer,
            ..
        },
        JournalEvent::RunAnswered {
            slot_idx: b_slot_idx,
            answer: b_answer,
            ..
        },
    ) = (a, b)
    {
        return a_slot_idx != b_slot_idx || a_answer != b_answer;
    }
    if let (
        JournalEvent::AskTimedOutEvent {
            step: a_step,
            attempt: a_attempt,
            ..
        },
        JournalEvent::AskTimedOutEvent {
            step: b_step,
            attempt: b_attempt,
            ..
        },
    ) = (a, b)
    {
        return a_step != b_step || a_attempt != b_attempt;
    }
    if let (
        JournalEvent::RunContinuation {
            carrier: a_carrier, ..
        },
        JournalEvent::RunContinuation {
            carrier: b_carrier, ..
        },
    ) = (a, b)
    {
        return a_carrier != b_carrier;
    }
    if let (
        JournalEvent::GateDecisionEvent {
            record: a_record, ..
        },
        JournalEvent::GateDecisionEvent {
            record: b_record, ..
        },
    ) = (a, b)
    {
        return a_record != b_record;
    }
    if let (
        JournalEvent::CompatibilityDecisionEvent {
            decision: a_decision,
            ..
        },
        JournalEvent::CompatibilityDecisionEvent {
            decision: b_decision,
            ..
        },
    ) = (a, b)
    {
        return a_decision != b_decision;
    }
    if let (
        JournalEvent::RunAdmissionBudget {
            artifact_digest: a_artifact_digest,
            input_digest: a_input_digest,
            policy_pin: a_policy_pin,
            granted_capabilities: a_granted_capabilities,
            policy: a_policy,
            budget: a_budget,
            ..
        },
        JournalEvent::RunAdmissionBudget {
            artifact_digest: b_artifact_digest,
            input_digest: b_input_digest,
            policy_pin: b_policy_pin,
            granted_capabilities: b_granted_capabilities,
            policy: b_policy,
            budget: b_budget,
            ..
        },
    ) = (a, b)
    {
        return a_artifact_digest != b_artifact_digest
            || a_input_digest != b_input_digest
            || a_policy_pin != b_policy_pin
            || a_granted_capabilities != b_granted_capabilities
            || a_policy != b_policy
            || a_budget != b_budget;
    }
    if let (
        JournalEvent::GateOpenedEvent {
            gate: a_gate,
            opened_at_ms: a_opened_at_ms,
            requester: a_requester,
            ..
        },
        JournalEvent::GateOpenedEvent {
            gate: b_gate,
            opened_at_ms: b_opened_at_ms,
            requester: b_requester,
            ..
        },
    ) = (a, b)
    {
        return a_gate != b_gate || a_opened_at_ms != b_opened_at_ms || a_requester != b_requester;
    }
    if let (
        JournalEvent::TenantAdmissionEvent {
            tenant: a_tenant,
            cost_units: a_cost_units,
            ..
        },
        JournalEvent::TenantAdmissionEvent {
            tenant: b_tenant,
            cost_units: b_cost_units,
            ..
        },
    ) = (a, b)
    {
        return a_tenant != b_tenant || a_cost_units != b_cost_units;
    }
    if let (
        JournalEvent::GateOpenedBoundEvent {
            gate: a_gate,
            opened_at_ms: a_opened_at_ms,
            requester: a_requester,
            ..
        },
        JournalEvent::GateOpenedBoundEvent {
            gate: b_gate,
            opened_at_ms: b_opened_at_ms,
            requester: b_requester,
            ..
        },
    ) = (a, b)
    {
        return a_gate != b_gate || a_opened_at_ms != b_opened_at_ms || a_requester != b_requester;
    }
    if let (
        JournalEvent::GateDecisionBoundEvent {
            record: a_record, ..
        },
        JournalEvent::GateDecisionBoundEvent {
            record: b_record, ..
        },
    ) = (a, b)
    {
        return a_record != b_record;
    }
    if let (
        JournalEvent::RunBudgetOriginEvent {
            started_millis: a_started_millis,
            ..
        },
        JournalEvent::RunBudgetOriginEvent {
            started_millis: b_started_millis,
            ..
        },
    ) = (a, b)
    {
        return a_started_millis != b_started_millis;
    }
    if let (
        JournalEvent::SuspensionDeadlineEvent {
            step: a_step,
            attempt: a_attempt,
            schedule_seq: a_schedule_seq,
            deadline_unix_ms: a_deadline_unix_ms,
            ..
        },
        JournalEvent::SuspensionDeadlineEvent {
            step: b_step,
            attempt: b_attempt,
            schedule_seq: b_schedule_seq,
            deadline_unix_ms: b_deadline_unix_ms,
            ..
        },
    ) = (a, b)
    {
        return a_step != b_step
            || a_attempt != b_attempt
            || a_schedule_seq != b_schedule_seq
            || a_deadline_unix_ms != b_deadline_unix_ms;
    }
    true
}
