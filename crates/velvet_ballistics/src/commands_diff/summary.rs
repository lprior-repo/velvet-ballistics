use vb_storage::events::JournalEvent;

// Compare complete records, but never render checkpoint bodies, continuation
// components, approval reasons, policy inputs or ticket credentials.
const REDACTED: &str = "[REDACTED]";

fn ticket_summary(ticket: &vb_core::action::ActionTicket) -> String {
    format!(
        "step={} action={} attempt={}",
        ticket.step.get(),
        ticket.action.get(),
        ticket.attempt
    )
}

pub fn diff_event_summary(event: &JournalEvent) -> serde_json::Value {
    match event {
        JournalEvent::RetryTimerScheduled {
            seq, step, attempt, ..
        } => serde_json::json!({
            "type": "RetryTimerScheduled", "seq": seq.get(), "step": step.get(),
            "attempt": attempt, "timer": REDACTED
        }),
        JournalEvent::RunAccepted { seq, .. } => {
            serde_json::json!({"type": "RunAccepted", "seq": seq.get()})
        }
        JournalEvent::RunAdmission { seq, policy, .. } => {
            serde_json::json!({"type": "RunAdmission", "seq": seq.get(), "policy": format!("{policy:?}")})
        }
        JournalEvent::StepStarted { seq, step, .. } => {
            serde_json::json!({"type": "StepStarted", "seq": seq.get(), "step": step.get()})
        }
        JournalEvent::StepSucceeded {
            seq, step, output, ..
        } => serde_json::json!({
            "type": "StepSucceeded",
            "seq": seq.get(),
            "step": step.get(),
            "output": output.get()
        }),
        JournalEvent::ActionScheduled {
            seq, step, action, ..
        } => serde_json::json!({
            "type": "ActionScheduled",
            "seq": seq.get(),
            "step": step.get(),
            "action": action.get()
        }),
        JournalEvent::ActionCompletedEvent {
            seq, step, action, ..
        } => serde_json::json!({
            "type": "ActionCompleted",
            "seq": seq.get(),
            "step": step.get(),
            "action": action.get()
        }),
        JournalEvent::ActionFailedEvent {
            seq, step, action, ..
        } => serde_json::json!({
            "type": "ActionFailed",
            "seq": seq.get(),
            "step": step.get(),
            "action": action.get()
        }),
        JournalEvent::SlotWrittenEvent {
            seq, slot, value, ..
        } => serde_json::json!({
            "type": "SlotWritten",
            "seq": seq.get(),
            "slot": slot.get(),
            "has_value": value.is_some()
        }),
        JournalEvent::SuspensionDeadlineEvent {
            seq,
            step,
            deadline_unix_ms,
            ..
        } => serde_json::json!({
            "type": "SuspensionDeadline",
            "seq": seq.get(),
            "step": step.get(),
            "deadline_unix_ms": deadline_unix_ms
        }),
        JournalEvent::WaitScheduledEvent { seq, step, .. } => {
            serde_json::json!({"type": "WaitScheduled", "seq": seq.get(), "step": step.get()})
        }
        JournalEvent::AskScheduledEvent { seq, step, .. } => {
            serde_json::json!({"type": "AskScheduled", "seq": seq.get(), "step": step.get()})
        }
        JournalEvent::AskAnsweredEvent { seq, step, .. } => {
            serde_json::json!({"type": "AskAnswered", "seq": seq.get(), "step": step.get()})
        }
        JournalEvent::RetryScheduledEvent { seq, step, .. } => {
            serde_json::json!({"type": "RetryScheduled", "seq": seq.get(), "step": step.get()})
        }
        JournalEvent::RunCancelled { seq, .. } => {
            serde_json::json!({"type": "RunCancelled", "seq": seq.get()})
        }
        JournalEvent::RunFinished { seq, result, .. } => {
            serde_json::json!({"type": "RunFinished", "seq": seq.get(), "result": result.get()})
        }
        JournalEvent::RunFailedEvent { seq, .. } => {
            serde_json::json!({"type": "RunFailed", "seq": seq.get()})
        }
        JournalEvent::RunResumed { run, .. } => {
            serde_json::json!({"type": "RunResumed", "run": run.get()})
        }
        JournalEvent::RunRetried { run, .. } => {
            serde_json::json!({"type": "RunRetried", "run": run.get()})
        }
        JournalEvent::RunAnswered { run, slot_idx, .. } => {
            serde_json::json!({"type": "RunAnswered", "run": run.get(), "slot_idx": slot_idx.get()})
        }
        JournalEvent::RetryCheckpoint {
            seq, attempt, step, ..
        } => serde_json::json!({
            "type": "RetryCheckpoint", "seq": seq.get(), "attempt": attempt, "step": step.get()
        }),
        JournalEvent::StepFailed { seq, step, .. } => {
            serde_json::json!({"type": "StepFailed", "seq": seq.get(), "step": step.get()})
        }
        JournalEvent::RunKilled { seq, .. } => {
            serde_json::json!({"type": "RunKilled", "seq": seq.get()})
        }
        JournalEvent::PolicyDecisionEvent { run, decision, .. } => serde_json::json!({
            "type": "PolicyDecision", "run": run.get(), "decision": format!("{:?}", decision.outcome)
        }),
        JournalEvent::RunContinuation { .. } => serde_json::json!({
            "type": "RunContinuation", "carrier": REDACTED
        }),
        JournalEvent::CompatibilityDecisionEvent { run, decision, .. } => serde_json::json!({
            "type": "CompatibilityDecision", "run": run.get(), "decision": format!("{:?}", decision.decision_code)
        }),
        JournalEvent::GateDecisionEvent { run, .. } => serde_json::json!({
            "type": "GateDecision", "run": run.get(), "record": REDACTED
        }),
        JournalEvent::GateOpenedEvent { run, .. } => serde_json::json!({
            "type": "GateOpened", "run": run.get(), "gate": REDACTED
        }),
        JournalEvent::TenantAdmissionEvent {
            run,
            tenant,
            cost_units,
            ..
        } => serde_json::json!({
            "type": "TenantAdmission", "run": run.get(), "tenant": tenant.get(), "cost_units": cost_units
        }),
        JournalEvent::GateOpenedBoundEvent { run, .. } => serde_json::json!({
            "type": "GateOpenedBound", "run": run.get(), "gate": REDACTED
        }),
        JournalEvent::GateDecisionBoundEvent { run, .. } => serde_json::json!({
            "type": "GateDecisionBound", "run": run.get(), "record": REDACTED
        }),
        JournalEvent::RunAdmissionBudget { seq, policy, .. } => serde_json::json!({
            "type": "RunAdmissionBudget", "seq": seq.get(), "policy": format!("{policy:?}")
        }),
        JournalEvent::RunBudgetOriginEvent {
            run,
            started_millis,
            ..
        } => serde_json::json!({
            "type": "RunBudgetOrigin", "run": run.get(), "started_millis": started_millis
        }),
        JournalEvent::ActionScheduledTicket {
            ticket,
            input,
            output,
            ..
        } => serde_json::json!({
            "type": "ActionScheduledTicket", "ticket": ticket_summary(ticket), "input": input.get(), "output": output.get()
        }),
        JournalEvent::ActionCompletedEnvelope { ticket, output, .. } => serde_json::json!({
            "type": "ActionCompletedEnvelope", "ticket": ticket_summary(ticket), "output": output.get()
        }),
        JournalEvent::ActionAbandoned { ticket, .. } => serde_json::json!({
            "type": "ActionAbandoned", "ticket": ticket_summary(ticket)
        }),
        JournalEvent::WaitResolvedEvent { seq, step, .. } => serde_json::json!({
            "type": "WaitResolved", "seq": seq.get(), "step": step.get()
        }),
        JournalEvent::AskTimedOutEvent { seq, step, .. } => serde_json::json!({
            "type": "AskTimedOut", "seq": seq.get(), "step": step.get()
        }),
    }
}

pub fn event_name(event: &JournalEvent) -> &'static str {
    match event {
        JournalEvent::RetryTimerScheduled { .. } => "RetryTimerScheduled",
        JournalEvent::RunAccepted { .. } => "RunAccepted",
        JournalEvent::RunAdmission { .. } => "RunAdmission",
        JournalEvent::RetryCheckpoint { .. } => "RetryCheckpoint",
        JournalEvent::StepStarted { .. } => "StepStarted",
        JournalEvent::StepSucceeded { .. } => "StepSucceeded",
        JournalEvent::StepFailed { .. } => "StepFailed",
        JournalEvent::ActionScheduled { .. } => "ActionScheduled",
        JournalEvent::ActionCompletedEvent { .. } => "ActionCompleted",
        JournalEvent::ActionFailedEvent { .. } => "ActionFailed",
        JournalEvent::SlotWrittenEvent { .. } => "SlotWritten",
        JournalEvent::SuspensionDeadlineEvent { .. } => "SuspensionDeadline",
        JournalEvent::WaitScheduledEvent { .. } => "WaitScheduled",
        JournalEvent::AskScheduledEvent { .. } => "AskScheduled",
        JournalEvent::AskAnsweredEvent { .. } => "AskAnswered",
        JournalEvent::RetryScheduledEvent { .. } => "RetryScheduled",
        JournalEvent::RunCancelled { .. } => "RunCancelled",
        JournalEvent::RunFinished { .. } => "RunFinished",
        JournalEvent::RunFailedEvent { .. } => "RunFailed",
        JournalEvent::RunKilled { .. } => "RunKilled",
        JournalEvent::RunResumed { .. } => "RunResumed",
        JournalEvent::RunRetried { .. } => "RunRetried",
        JournalEvent::RunAnswered { .. } => "RunAnswered",
        JournalEvent::PolicyDecisionEvent { .. } => "PolicyDecision",
        JournalEvent::RunContinuation { .. } => "RunContinuation",
        JournalEvent::CompatibilityDecisionEvent { .. } => "CompatibilityDecision",
        JournalEvent::GateDecisionEvent { .. } => "GateDecision",
        JournalEvent::GateOpenedEvent { .. } => "GateOpened",
        JournalEvent::TenantAdmissionEvent { .. } => "TenantAdmission",
        JournalEvent::GateOpenedBoundEvent { .. } => "GateOpenedBound",
        JournalEvent::GateDecisionBoundEvent { .. } => "GateDecisionBound",
        JournalEvent::RunAdmissionBudget { .. } => "RunAdmissionBudget",
        JournalEvent::RunBudgetOriginEvent { .. } => "RunBudgetOrigin",
        JournalEvent::ActionScheduledTicket { .. } => "ActionScheduledTicket",
        JournalEvent::ActionCompletedEnvelope { .. } => "ActionCompletedEnvelope",
        JournalEvent::ActionAbandoned { .. } => "ActionAbandoned",
        JournalEvent::WaitResolvedEvent { .. } => "WaitResolved",
        JournalEvent::AskTimedOutEvent { .. } => "AskTimedOut",
    }
}
