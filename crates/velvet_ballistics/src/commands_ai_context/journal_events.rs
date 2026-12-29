#![forbid(unsafe_code)]

use serde_json::{Map, Value};

use super::{RunStatus, push_unique_u32};

pub(crate) fn ai_journal_events(
    events: &[vb_storage::JournalEvent],
    snapshot: Option<&vb_storage::RunSnapshot>,
) -> Vec<Value> {
    events
        .iter()
        .map(|event| ai_event_to_json(event, snapshot))
        .collect()
}

fn ai_event_to_json(
    event: &vb_storage::JournalEvent,
    snapshot: Option<&vb_storage::RunSnapshot>,
) -> Value {
    let value = event_to_json(event);
    match (event, value) {
        (
            vb_storage::JournalEvent::SlotWrittenEvent {
                slot,
                value: bytes,
                extra,
                ..
            },
            Value::Object(object),
        ) => Value::Object(Map::from_iter(object.into_iter().chain([
            ("slot".to_string(), Value::from(slot.get())),
            (
                "value".to_string(),
                redacted_slot_value(*slot, bytes.as_ref(), extra.as_deref(), snapshot),
            ),
        ]))),
        (_, value) => value,
    }
}

pub(crate) fn redacted_slot_value(
    slot: vb_core::SlotIdx,
    value: Option<&Vec<u8>>,
    extra: Option<&[u8]>,
    snapshot: Option<&vb_storage::RunSnapshot>,
) -> Value {
    if slot_is_secret_or_derived(slot, snapshot)
        || crate::commands_diff::slot_value_is_hidden(extra)
    {
        return Value::String("[REDACTED]".to_string());
    }
    value.map_or(Value::Null, |bytes| {
        postcard::from_bytes::<vb_core::SlotValue>(bytes)
            .map_or(Value::String("[UNDECODED]".to_string()), |slot_value| {
                Value::String(slot_value.to_string())
            })
    })
}

fn slot_is_secret_or_derived(
    slot: vb_core::SlotIdx,
    snapshot: Option<&vb_storage::RunSnapshot>,
) -> bool {
    snapshot
        .and_then(|snapshot| snapshot.taint.get(slot.as_usize()))
        .is_some_and(|raw| matches!(*raw, 1 | 2))
}

pub(crate) fn ai_action_contracts(
    events: &[vb_storage::JournalEvent],
    workflow_actions: Option<&Value>,
) -> Value {
    let workflow_ids = workflow_actions
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|value| value.as_u64().and_then(|raw| u32::try_from(raw).ok()));
    let event_ids = events.iter().filter_map(|event| match event {
        vb_storage::JournalEvent::ActionScheduled { action, .. }
        | vb_storage::JournalEvent::ActionCompletedEvent { action, .. }
        | vb_storage::JournalEvent::ActionFailedEvent { action, .. } => {
            Some(u32::from(action.get()))
        }
        _ => None,
    });
    Value::Array(
        workflow_ids
            .chain(event_ids)
            .fold(Vec::<u32>::new(), push_unique_u32)
            .into_iter()
            .map(inferred_action_contract_json)
            .collect(),
    )
}

fn inferred_action_contract_json(action: u32) -> Value {
    serde_json::json!({
        "action": action,
        "contract_status": "inferred_from_compiled_ir_and_journal",
        "contract": {
            "id": action,
            "source": "compiled_ir_do_node_or_action_event",
            "input_slot_count": null,
            "output_slot_count": null,
            "max_input_bytes": null,
            "max_output_bytes": null,
            "timeout_ms": null,
            "idempotency": "unknown_not_embedded",
            "side_effect": "unknown_not_embedded",
            "retry_safety": "unknown_not_embedded",
            "required_capabilities": []
        }
    })
}

pub(crate) fn trace_ring_snapshot() -> Value {
    serde_json::json!({
        "available": false,
        "reason": "TraceRing is volatile in-memory runtime state; this packet does not fabricate a durable trace snapshot",
        "fabricated": false,
        "events": []
    })
}

pub(crate) fn run_status_from_events(events: &[vb_storage::JournalEvent]) -> RunStatus {
    match vb_storage::journal::incident::derive_lifecycle_state_from_events(events) {
        vb_core::workflow::LifecycleState::Completed => RunStatus::Finished,
        vb_core::workflow::LifecycleState::Failed => RunStatus::Failed,
        vb_core::workflow::LifecycleState::Cancelled => RunStatus::Cancelled,
        _ => RunStatus::Running,
    }
}

fn event_to_json(event: &vb_storage::JournalEvent) -> Value {
    match event {
        vb_storage::JournalEvent::RunAccepted { seq, run, workflow } => {
            serde_json::json!({"seq": seq.get(), "type": "RunAccepted", "run": run.get(), "workflow": format!("{:?}", workflow)})
        }
        vb_storage::JournalEvent::RunAdmission {
            seq,
            artifact_digest,
            granted_capabilities,
            policy,
            ..
        } => serde_json::json!({
            "seq": seq.get(),
            "type": "RunAdmission",
            "artifact_digest": format!("{artifact_digest:?}"),
            "granted_capabilities": format!("{granted_capabilities:?}"),
            "policy": format!("{policy:?}")
        }),
        vb_storage::JournalEvent::StepStarted { seq, step, .. } => {
            serde_json::json!({"seq": seq.get(), "type": "StepStarted", "step": step.get()})
        }
        vb_storage::JournalEvent::StepSucceeded {
            seq, step, output, ..
        } => {
            serde_json::json!({"seq": seq.get(), "type": "StepSucceeded", "step": step.get(), "output": output.get()})
        }
        vb_storage::JournalEvent::ActionScheduled {
            seq, step, action, ..
        } => {
            serde_json::json!({"seq": seq.get(), "type": "ActionScheduled", "step": step.get(), "action": action.get()})
        }
        vb_storage::JournalEvent::ActionCompletedEvent {
            seq, step, action, ..
        } => {
            serde_json::json!({"seq": seq.get(), "type": "ActionCompleted", "step": step.get(), "action": action.get()})
        }
        vb_storage::JournalEvent::ActionFailedEvent {
            seq, step, action, ..
        } => {
            serde_json::json!({"seq": seq.get(), "type": "ActionFailed", "step": step.get(), "action": action.get()})
        }
        vb_storage::JournalEvent::SlotWrittenEvent { seq, slot, .. } => {
            serde_json::json!({"seq": seq.get(), "type": "SlotWritten", "slot": slot.get()})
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
            serde_json::json!({"seq": seq.get(), "type": "WaitScheduled", "step": step.get()})
        }
        vb_storage::JournalEvent::AskScheduledEvent { seq, step, .. } => {
            serde_json::json!({"seq": seq.get(), "type": "AskScheduled", "step": step.get()})
        }
        vb_storage::JournalEvent::AskAnsweredEvent { seq, step, .. } => {
            serde_json::json!({"seq": seq.get(), "type": "AskAnswered", "step": step.get()})
        }
        vb_storage::JournalEvent::RetryScheduledEvent { seq, step, .. } => {
            serde_json::json!({"seq": seq.get(), "type": "RetryScheduled", "step": step.get()})
        }
        vb_storage::JournalEvent::RunCancelled { seq, .. } => {
            serde_json::json!({"seq": seq.get(), "type": "RunCancelled"})
        }
        vb_storage::JournalEvent::RunFinished { seq, result, .. } => {
            serde_json::json!({"seq": seq.get(), "type": "RunFinished", "result": result.get()})
        }
        vb_storage::JournalEvent::RunFailedEvent { seq, .. } => {
            serde_json::json!({"seq": seq.get(), "type": "RunFailed"})
        }
        vb_storage::JournalEvent::RunResumed {
            run,
            seq: _,
            timestamp,
        } => {
            serde_json::json!({"type": "RunResumed", "run": run.get(), "timestamp": timestamp.to_rfc3339()})
        }
        vb_storage::JournalEvent::RunRetried {
            run,
            seq: _,
            timestamp,
        } => {
            serde_json::json!({"type": "RunRetried", "run": run.get(), "timestamp": timestamp.to_rfc3339()})
        }
        vb_storage::JournalEvent::RunAnswered {
            run,
            seq: _,
            slot_idx,
            answer,
            timestamp,
        } => {
            serde_json::json!({"type": "RunAnswered", "run": run.get(), "slot_idx": slot_idx.get(), "answer": format!("{:?}", answer), "timestamp": timestamp.to_rfc3339()})
        }
        _ => serde_json::json!({"type": "Unknown"}),
    }
}

#[cfg(test)]
mod tests {
    use super::ai_journal_events;

    #[test]
    fn ai_packet_hides_a_number_the_journal_marks_secret() -> Result<(), Box<dyn std::error::Error>>
    {
        let value = postcard::to_allocvec(&vb_core::SlotValue::I64(471_101))?;
        let secret = vb_storage::encode_slot_written_extra(vb_core::Taint::Secret, None)
            .map_err(|error| format!("{error:?}"))?;
        let event = vb_storage::JournalEvent::SlotWrittenEvent {
            run: vb_core::RunId::new(1),
            seq: vb_storage::EventSeq::new(1),
            slot: vb_core::SlotIdx::ZERO,
            value: Some(value),
            extra: Some(secret),
            attempt: 1,
        };
        let packet = ai_journal_events(&[event], None);
        let shown = packet
            .first()
            .and_then(|row| row.get("value"))
            .and_then(serde_json::Value::as_str);
        if shown != Some("[REDACTED]") {
            return Err(format!("secret number printed: {shown:?}").into());
        }
        Ok(())
    }
}
