#![forbid(unsafe_code)]

use vb_storage::events::JournalEvent;

mod middle;
mod tail;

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
    if middle::events_differ(a, b) {
        return true;
    }
    if let (JournalEvent::RunResumed { .. }, JournalEvent::RunResumed { .. }) = (a, b) {
        return false;
    }
    if let (JournalEvent::RunRetried { .. }, JournalEvent::RunRetried { .. }) = (a, b) {
        return false;
    }
    tail::events_differ(a, b)
}
