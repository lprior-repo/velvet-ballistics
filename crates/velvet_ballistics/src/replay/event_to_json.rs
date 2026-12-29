#![forbid(unsafe_code)]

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
        vb_storage::JournalEvent::CompatibilityDecisionEvent { seq, run, decision } => {
            serde_json::json!({
                "seq": seq.get(), "type": "CompatibilityDecision", "run": run.get(), "decision": format!("{decision:?}")
            })
        }
        vb_storage::JournalEvent::StepStarted { seq, step, .. } => {
            serde_json::json!({
                "seq": seq.get(),
                "type": "StepStarted",
                "step": step.get()
            })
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
            serde_json::json!({
                "seq": seq.get(),
                "type": "StepFailed",
                "step": step.get()
            })
        }
        vb_storage::JournalEvent::ActionScheduled {
            seq,
            step: _,
            action,
            ..
        } => {
            serde_json::json!({
                "seq": seq.get(),
                "type": "ActionScheduled",
                "action": action.get()
            })
        }
        vb_storage::JournalEvent::ActionCompletedEvent {
            seq,
            step: _,
            action,
            ..
        } => {
            serde_json::json!({
                "seq": seq.get(),
                "type": "ActionCompleted",
                "action": action.get()
            })
        }
        vb_storage::JournalEvent::ActionFailedEvent {
            seq,
            step: _,
            action,
            ..
        } => {
            serde_json::json!({
                "seq": seq.get(),
                "type": "ActionFailed",
                "action": action.get()
            })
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
            serde_json::json!({
                "seq": seq.get(),
                "type": "WaitScheduled",
                "step": step.get()
            })
        }
        vb_storage::JournalEvent::AskScheduledEvent { seq, step, .. } => {
            serde_json::json!({
                "seq": seq.get(),
                "type": "AskScheduled",
                "step": step.get()
            })
        }
        vb_storage::JournalEvent::AskAnsweredEvent { seq, step, .. } => {
            serde_json::json!({
                "seq": seq.get(),
                "type": "AskAnswered",
                "step": step.get()
            })
        }
        vb_storage::JournalEvent::RetryScheduledEvent { seq, step, .. } => {
            serde_json::json!({
                "seq": seq.get(),
                "type": "RetryScheduled",
                "step": step.get()
            })
        }
        vb_storage::JournalEvent::RunCancelled { seq, .. } => {
            serde_json::json!({
                "seq": seq.get(),
                "type": "RunCancelled"
            })
        }
        vb_storage::JournalEvent::RunFinished { seq, result, .. } => {
            serde_json::json!({
                "seq": seq.get(),
                "type": "RunFinished",
                "result": result.get()
            })
        }
        vb_storage::JournalEvent::RunFailedEvent { seq, .. } => {
            serde_json::json!({
                "seq": seq.get(),
                "type": "RunFailed"
            })
        }
        vb_storage::JournalEvent::RunResumed {
            run,
            seq: _,
            timestamp,
        } => {
            serde_json::json!({
                "type": "RunResumed",
                "run": run.get(),
                "timestamp": timestamp.to_rfc3339()
            })
        }
        vb_storage::JournalEvent::RunRetried {
            run,
            seq: _,
            timestamp,
        } => {
            serde_json::json!({
                "type": "RunRetried",
                "run": run.get(),
                "timestamp": timestamp.to_rfc3339()
            })
        }
        vb_storage::JournalEvent::RunAnswered {
            run,
            seq: _,
            slot_idx,
            answer,
            timestamp,
        } => {
            serde_json::json!({
                "type": "RunAnswered",
                "run": run.get(),
                "slot_idx": slot_idx.get(),
                "answer": format!("{:?}", answer),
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
                "ticket": format!("{ticket:?}"),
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
                "ticket": format!("{ticket:?}"),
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
                "ticket": format!("{ticket:?}")
            })
        }
        vb_storage::JournalEvent::WaitResolvedEvent { seq, step, .. } => {
            serde_json::json!({
                "seq": seq.get(),
                "type": "WaitResolved",
                "step": step.get()
            })
        }
        vb_storage::JournalEvent::RunKilled { seq, .. } => {
            serde_json::json!({
                "seq": seq.get(),
                "type": "RunKilled"
            })
        }
        vb_storage::JournalEvent::AskTimedOutEvent { seq, step, .. } => {
            serde_json::json!({
                "seq": seq.get(),
                "type": "AskTimedOut",
                "step": step.get()
            })
        }
        vb_storage::JournalEvent::RetryTimerScheduled {
            seq,
            run,
            step,
            attempt,
            timer,
        } => serde_json::json!({
            "seq": seq.get(), "type": "RetryTimerScheduled", "run": run.get(), "step": step.get(), "attempt": attempt, "timer": format!("{timer:?}")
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
            serde_json::json!({"seq": seq.get(), "type": "PolicyDecision", "run": run.get(), "decision": format!("{decision:?}")})
        }
        vb_storage::JournalEvent::GateDecisionEvent { seq, run, record } => {
            serde_json::json!({"seq": seq.get(), "type": "GateDecision", "run": run.get(), "record": format!("{record:?}")})
        }
        vb_storage::JournalEvent::GateOpenedEvent {
            seq,
            run,
            gate,
            opened_at_ms,
            requester,
        } => {
            serde_json::json!({"seq": seq.get(), "type": "GateOpened", "run": run.get(), "gate": format!("{gate:?}"), "opened_at_ms": opened_at_ms, "requester": format!("{requester:?}")})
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
            gate,
            opened_at_ms,
            requester,
        } => {
            serde_json::json!({"seq": seq.get(), "type": "GateOpenedBound", "run": run.get(), "gate": format!("{gate:?}"), "opened_at_ms": opened_at_ms, "requester": format!("{requester:?}")})
        }
        vb_storage::JournalEvent::GateDecisionBoundEvent { seq, run, record } => {
            serde_json::json!({"seq": seq.get(), "type": "GateDecisionBound", "run": run.get(), "record": format!("{record:?}")})
        }
        vb_storage::JournalEvent::RunAdmissionBudget {
            seq,
            run,
            artifact_digest,
            input_digest,
            policy_pin,
            granted_capabilities,
            policy,
            budget,
        } => {
            serde_json::json!({"seq": seq.get(), "type": "RunAdmissionBudget", "run": run.get(), "artifact_digest": format!("{artifact_digest:?}"), "input_digest": format!("{input_digest:?}"), "policy_pin": format!("{policy_pin:?}"), "granted_capabilities": format!("{granted_capabilities:?}"), "policy": format!("{policy:?}"), "budget": format!("{budget:?}")})
        }
        vb_storage::JournalEvent::RunBudgetOriginEvent {
            seq,
            run,
            started_millis,
        } => {
            serde_json::json!({"seq": seq.get(), "type": "RunBudgetOrigin", "run": run.get(), "started_millis": started_millis})
        }
        vb_storage::JournalEvent::RunContinuation { carrier } => serde_json::json!({
            "type": "RunContinuation", "carrier": format!("{carrier:?}")
        }),
    }
}
