#![forbid(unsafe_code)]

mod identity;

pub(crate) fn event_to_json(event: &vb_storage::JournalEvent) -> serde_json::Value {
    match event {
        vb_storage::JournalEvent::RunAccepted { seq, run, workflow } => {
            serde_json::json!({
                "seq": seq.get(),
                "type": "RunAccepted",
                "run": run.get(),
                "workflow": format!("{:?}", workflow)
            })
        }
        vb_storage::JournalEvent::RunAdmission {
            input_digest,
            seq,
            run,
            artifact_digest,
            granted_capabilities,
            policy,
            policy_pin,
        } => {
            serde_json::json!({
                "seq": seq.get(),
                "type": "RunAdmission",
                "run": run.get(),
                "artifact_digest": format!("{artifact_digest:?}"),
                "input_digest": format!("{input_digest:?}"),
                "granted_capabilities": format!("{granted_capabilities:?}"),
                "policy": format!("{policy:?}"),
                "policy_pin": format!("{policy_pin:?}")
            })
        }
        vb_storage::JournalEvent::CompatibilityDecisionEvent { seq, run, .. } => {
            serde_json::json!({
                "seq": seq.get(), "type": "CompatibilityDecisionEvent", "run": run.get()
            })
        }
        vb_storage::JournalEvent::StepStarted { seq, step, .. } => {
            identity::step(*seq, "StepStarted", *step)
        }
        vb_storage::JournalEvent::StepSucceeded {
            seq,
            step: _,
            output,
            ..
        } => {
            serde_json::json!({
                "seq": seq.get(),
                "type": "StepSucceeded",
                "output": output.get()
            })
        }
        vb_storage::JournalEvent::StepFailed { seq, step, .. } => {
            identity::step(*seq, "StepFailed", *step)
        }
        vb_storage::JournalEvent::ActionScheduled { seq, action, .. } => {
            identity::action(*seq, "ActionScheduled", *action)
        }
        vb_storage::JournalEvent::ActionCompletedEvent { seq, action, .. } => {
            identity::action(*seq, "ActionCompleted", *action)
        }
        vb_storage::JournalEvent::ActionFailedEvent { seq, action, .. } => {
            identity::action(*seq, "ActionFailed", *action)
        }
        vb_storage::JournalEvent::SlotWrittenEvent { seq, slot, .. } => {
            serde_json::json!({
                "seq": seq.get(),
                "type": "SlotWritten",
                "slot": slot.get()
            })
        }
        vb_storage::JournalEvent::SuspensionDeadlineEvent {
            seq,
            step,
            deadline_unix_ms,
            ..
        } => serde_json::json!({
            "seq": seq.get(),
            "type": "SuspensionDeadline",
            "step": step.get(),
            "deadline_unix_ms": deadline_unix_ms
        }),
        vb_storage::JournalEvent::WaitScheduledEvent { seq, step, .. } => {
            identity::step(*seq, "WaitScheduled", *step)
        }
        vb_storage::JournalEvent::AskScheduledEvent { seq, step, .. } => {
            identity::step(*seq, "AskScheduled", *step)
        }
        vb_storage::JournalEvent::AskAnsweredEvent { seq, step, .. } => {
            identity::step(*seq, "AskAnswered", *step)
        }
        vb_storage::JournalEvent::RetryScheduledEvent { seq, step, .. } => {
            identity::step(*seq, "RetryScheduled", *step)
        }
        vb_storage::JournalEvent::RunCancelled { seq, .. } => {
            identity::terminal(*seq, "RunCancelled")
        }
        vb_storage::JournalEvent::RunFinished { seq, result, .. } => {
            serde_json::json!({
                "seq": seq.get(),
                "type": "RunFinished",
                "result": result.get()
            })
        }
        vb_storage::JournalEvent::RunFailedEvent { seq, .. } => {
            identity::terminal(*seq, "RunFailed")
        }
        vb_storage::JournalEvent::RunResumed {
            run,
            seq,
            timestamp,
        } => {
            serde_json::json!({
                "seq": seq.get(),
                "type": "RunResumed",
                "run": run.get(),
                "timestamp": timestamp.to_rfc3339()
            })
        }
        vb_storage::JournalEvent::RunRetried {
            run,
            seq,
            timestamp,
        } => {
            serde_json::json!({
                "seq": seq.get(),
                "type": "RunRetried",
                "run": run.get(),
                "timestamp": timestamp.to_rfc3339()
            })
        }
        vb_storage::JournalEvent::RunAnswered {
            run,
            seq,
            slot_idx,
            answer: _,
            timestamp,
        } => {
            serde_json::json!({
                "seq": seq.get(),
                "type": "RunAnswered",
                "run": run.get(),
                "slot_idx": slot_idx.get(),
                "answer": "[REDACTED]",
                "timestamp": timestamp.to_rfc3339()
            })
        }
        vb_storage::JournalEvent::ActionScheduledTicket {
            seq,
            run,
            ticket,
            input,
            output,
            action_abi_digest,
        } => {
            serde_json::json!({
                "seq": seq.get(),
                "type": "ActionScheduledTicket",
                "run": run.get(),
                "ticket": crate::events::ticket_summary(ticket),
                "input": input.get(),
                "output": output.get(),
                "action_abi_digest": format!("{action_abi_digest:?}")
            })
        }
        vb_storage::JournalEvent::ActionCompletedEnvelope {
            seq,
            run,
            ticket,
            output,
            outcome,
            value: _,
            encoded_len,
            taint,
            value_digest,
            action_abi_digest,
            ..
        } => {
            serde_json::json!({
                "seq": seq.get(),
                "type": "ActionCompletedEnvelope",
                "run": run.get(),
                "ticket": crate::events::ticket_summary(ticket),
                "output": output.get(),
                "outcome": format!("{outcome:?}"),
                "encoded_len": encoded_len,
                "taint": format!("{taint:?}"),
                "value_digest": format!("{value_digest:?}"),
                "action_abi_digest": format!("{action_abi_digest:?}")
            })
        }
        vb_storage::JournalEvent::ActionAbandoned { seq, run, ticket } => {
            serde_json::json!({
                "seq": seq.get(),
                "type": "ActionAbandoned",
                "run": run.get(),
                "ticket": crate::events::ticket_summary(ticket)
            })
        }
        vb_storage::JournalEvent::WaitResolvedEvent { seq, step, .. } => {
            identity::step(*seq, "WaitResolved", *step)
        }
        vb_storage::JournalEvent::RunKilled { seq, .. } => identity::terminal(*seq, "RunKilled"),
        vb_storage::JournalEvent::AskTimedOutEvent { seq, step, .. } => {
            identity::step(*seq, "AskTimedOut", *step)
        }
        vb_storage::JournalEvent::RetryTimerScheduled {
            seq,
            run,
            step,
            attempt,
            timer: _,
        } => serde_json::json!({
            "seq": seq.get(), "type": "RetryTimerScheduled", "run": run.get(), "step": step.get(), "attempt": attempt, "timer": "[REDACTED]"
        }),
        vb_storage::JournalEvent::RetryCheckpoint {
            seq,
            run,
            step,
            attempt,
            payload_digest,
            ..
        } => serde_json::json!({
            "seq": seq.get(), "type": "RetryCheckpoint", "run": run.get(), "step": step.get(), "attempt": attempt, "payload_digest": format!("{payload_digest:?}")
        }),
        vb_storage::JournalEvent::PolicyDecisionEvent { seq, run, decision } => {
            serde_json::json!({"seq": seq.get(), "type": "PolicyDecision", "run": run.get(), "decision": format!("{:?}", decision.outcome)})
        }
        vb_storage::JournalEvent::GateDecisionEvent { seq, run, .. } => {
            serde_json::json!({"seq": seq.get(), "type": "GateDecision", "run": run.get(), "record": "[REDACTED]"})
        }
        vb_storage::JournalEvent::GateOpenedEvent {
            seq,
            run,
            gate: _,
            opened_at_ms,
            requester: _,
        } => {
            serde_json::json!({"seq": seq.get(), "type": "GateOpened", "run": run.get(), "gate": "[REDACTED]", "opened_at_ms": opened_at_ms, "requester": "[REDACTED]"})
        }
        vb_storage::JournalEvent::TenantAdmissionEvent {
            seq,
            run,
            tenant,
            cost_units,
        } => {
            serde_json::json!({"seq": seq.get(), "type": "TenantAdmission", "run": run.get(), "tenant": format!("{tenant:?}"), "cost_units": cost_units})
        }
        vb_storage::JournalEvent::GateOpenedBoundEvent {
            seq,
            run,
            gate: _,
            opened_at_ms,
            requester: _,
        } => {
            serde_json::json!({"seq": seq.get(), "type": "GateOpenedBound", "run": run.get(), "gate": "[REDACTED]", "opened_at_ms": opened_at_ms, "requester": "[REDACTED]"})
        }
        vb_storage::JournalEvent::GateDecisionBoundEvent { seq, run, .. } => {
            serde_json::json!({"seq": seq.get(), "type": "GateDecisionBound", "run": run.get(), "record": "[REDACTED]"})
        }
        vb_storage::JournalEvent::RunAdmissionBudget { seq, run, .. } => serde_json::json!({
            "seq": seq.get(), "type": "RunAdmissionBudget", "run": run.get()
        }),
        vb_storage::JournalEvent::RunBudgetOriginEvent { seq, run, .. } => serde_json::json!({
            "seq": seq.get(), "type": "RunBudgetOriginEvent", "run": run.get()
        }),
        vb_storage::JournalEvent::RunContinuation { .. } => serde_json::json!({
            "seq": event.seq().get(), "run": event.run_id().get(), "type": "RunContinuation", "carrier": "[REDACTED]"
        }),
    }
}
