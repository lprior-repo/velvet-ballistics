#![forbid(unsafe_code)]

use vb_storage::events::JournalEvent;

pub fn events_differ(a: &JournalEvent, b: &JournalEvent) -> bool {
    if let (
        JournalEvent::RetryTimerScheduled {
            step: a_step,
            attempt: a_attempt,
            timer: a_timer,
            ..
        },
        JournalEvent::RetryTimerScheduled {
            step: b_step,
            attempt: b_attempt,
            timer: b_timer,
            ..
        },
    ) = (a, b)
    {
        return a_step != b_step || a_attempt != b_attempt || a_timer != b_timer;
    }
    if let (
        JournalEvent::RunAccepted {
            workflow: a_workflow,
            ..
        },
        JournalEvent::RunAccepted {
            workflow: b_workflow,
            ..
        },
    ) = (a, b)
    {
        return a_workflow != b_workflow;
    }
    if let (
        JournalEvent::RunAdmission {
            artifact_digest: a_artifact_digest,
            input_digest: a_input_digest,
            policy_pin: a_policy_pin,
            granted_capabilities: a_granted_capabilities,
            policy: a_policy,
            ..
        },
        JournalEvent::RunAdmission {
            artifact_digest: b_artifact_digest,
            input_digest: b_input_digest,
            policy_pin: b_policy_pin,
            granted_capabilities: b_granted_capabilities,
            policy: b_policy,
            ..
        },
    ) = (a, b)
    {
        return a_artifact_digest != b_artifact_digest
            || a_input_digest != b_input_digest
            || a_policy_pin != b_policy_pin
            || a_granted_capabilities != b_granted_capabilities
            || a_policy != b_policy;
    }
    if let (
        JournalEvent::RetryCheckpoint {
            attempt: a_attempt,
            step: a_step,
            payload_digest: a_payload_digest,
            payload: a_payload,
            ..
        },
        JournalEvent::RetryCheckpoint {
            attempt: b_attempt,
            step: b_step,
            payload_digest: b_payload_digest,
            payload: b_payload,
            ..
        },
    ) = (a, b)
    {
        return a_attempt != b_attempt
            || a_step != b_step
            || a_payload_digest != b_payload_digest
            || a_payload != b_payload;
    }
    if let (
        JournalEvent::StepStarted {
            step: a_step,
            attempt: a_attempt,
            ..
        },
        JournalEvent::StepStarted {
            step: b_step,
            attempt: b_attempt,
            ..
        },
    ) = (a, b)
    {
        return a_step != b_step || a_attempt != b_attempt;
    }
    if let (
        JournalEvent::StepSucceeded {
            step: a_step,
            output: a_output,
            ..
        },
        JournalEvent::StepSucceeded {
            step: b_step,
            output: b_output,
            ..
        },
    ) = (a, b)
    {
        return a_step != b_step || a_output != b_output;
    }
    if let (
        JournalEvent::StepFailed {
            step: a_step,
            attempt: a_attempt,
            ..
        },
        JournalEvent::StepFailed {
            step: b_step,
            attempt: b_attempt,
            ..
        },
    ) = (a, b)
    {
        return a_step != b_step || a_attempt != b_attempt;
    }
    if let (
        JournalEvent::ActionScheduled {
            step: a_step,
            action: a_action,
            attempt: a_attempt,
            ..
        },
        JournalEvent::ActionScheduled {
            step: b_step,
            action: b_action,
            attempt: b_attempt,
            ..
        },
    ) = (a, b)
    {
        return a_step != b_step || a_action != b_action || a_attempt != b_attempt;
    }
    if let (
        JournalEvent::ActionCompletedEvent {
            step: a_step,
            action: a_action,
            attempt: a_attempt,
            ..
        },
        JournalEvent::ActionCompletedEvent {
            step: b_step,
            action: b_action,
            attempt: b_attempt,
            ..
        },
    ) = (a, b)
    {
        return a_step != b_step || a_action != b_action || a_attempt != b_attempt;
    }
    if let (
        JournalEvent::ActionScheduledTicket {
            ticket: a_ticket,
            input: a_input,
            output: a_output,
            action_abi_digest: a_action_abi_digest,
            ..
        },
        JournalEvent::ActionScheduledTicket {
            ticket: b_ticket,
            input: b_input,
            output: b_output,
            action_abi_digest: b_action_abi_digest,
            ..
        },
    ) = (a, b)
    {
        return a_ticket != b_ticket
            || a_input != b_input
            || a_output != b_output
            || a_action_abi_digest != b_action_abi_digest;
    }
    if let (
        JournalEvent::ActionCompletedEnvelope {
            ticket: a_ticket,
            output: a_output,
            outcome: a_outcome,
            value: a_value,
            encoded_len: a_encoded_len,
            taint: a_taint,
            value_digest: a_value_digest,
            action_abi_digest: a_action_abi_digest,
            ..
        },
        JournalEvent::ActionCompletedEnvelope {
            ticket: b_ticket,
            output: b_output,
            outcome: b_outcome,
            value: b_value,
            encoded_len: b_encoded_len,
            taint: b_taint,
            value_digest: b_value_digest,
            action_abi_digest: b_action_abi_digest,
            ..
        },
    ) = (a, b)
    {
        return a_ticket != b_ticket
            || a_output != b_output
            || a_outcome != b_outcome
            || a_value != b_value
            || a_encoded_len != b_encoded_len
            || a_taint != b_taint
            || a_value_digest != b_value_digest
            || a_action_abi_digest != b_action_abi_digest;
    }
    if let (
        JournalEvent::ActionFailedEvent {
            step: a_step,
            action: a_action,
            attempt: a_attempt,
            ..
        },
        JournalEvent::ActionFailedEvent {
            step: b_step,
            action: b_action,
            attempt: b_attempt,
            ..
        },
    ) = (a, b)
    {
        return a_step != b_step || a_action != b_action || a_attempt != b_attempt;
    }
    if let (
        JournalEvent::ActionAbandoned {
            ticket: a_ticket, ..
        },
        JournalEvent::ActionAbandoned {
            ticket: b_ticket, ..
        },
    ) = (a, b)
    {
        return a_ticket != b_ticket;
    }
    if let (
        JournalEvent::SlotWrittenEvent {
            slot: a_slot,
            value: a_value,
            extra: a_extra,
            attempt: a_attempt,
            ..
        },
        JournalEvent::SlotWrittenEvent {
            slot: b_slot,
            value: b_value,
            extra: b_extra,
            attempt: b_attempt,
            ..
        },
    ) = (a, b)
    {
        return a_slot != b_slot
            || a_value != b_value
            || a_extra != b_extra
            || a_attempt != b_attempt;
    }
    if let (
        JournalEvent::WaitScheduledEvent {
            step: a_step,
            attempt: a_attempt,
            ..
        },
        JournalEvent::WaitScheduledEvent {
            step: b_step,
            attempt: b_attempt,
            ..
        },
    ) = (a, b)
    {
        return a_step != b_step || a_attempt != b_attempt;
    }
    if let (
        JournalEvent::AskScheduledEvent {
            step: a_step,
            attempt: a_attempt,
            ..
        },
        JournalEvent::AskScheduledEvent {
            step: b_step,
            attempt: b_attempt,
            ..
        },
    ) = (a, b)
    {
        return a_step != b_step || a_attempt != b_attempt;
    }
    if let (
        JournalEvent::AskAnsweredEvent {
            step: a_step,
            attempt: a_attempt,
            ..
        },
        JournalEvent::AskAnsweredEvent {
            step: b_step,
            attempt: b_attempt,
            ..
        },
    ) = (a, b)
    {
        return a_step != b_step || a_attempt != b_attempt;
    }
    if let (
        JournalEvent::WaitResolvedEvent {
            step: a_step,
            attempt: a_attempt,
            ..
        },
        JournalEvent::WaitResolvedEvent {
            step: b_step,
            attempt: b_attempt,
            ..
        },
    ) = (a, b)
    {
        return a_step != b_step || a_attempt != b_attempt;
    }
    if let (
        JournalEvent::RetryScheduledEvent {
            step: a_step,
            attempt: a_attempt,
            ..
        },
        JournalEvent::RetryScheduledEvent {
            step: b_step,
            attempt: b_attempt,
            ..
        },
    ) = (a, b)
    {
        return a_step != b_step || a_attempt != b_attempt;
    }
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
    if let (JournalEvent::RunResumed { .. }, JournalEvent::RunResumed { .. }) = (a, b) {
        return false;
    }
    if let (JournalEvent::RunRetried { .. }, JournalEvent::RunRetried { .. }) = (a, b) {
        return false;
    }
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
