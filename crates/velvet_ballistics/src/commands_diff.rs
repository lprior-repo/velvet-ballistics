#![forbid(unsafe_code)]
#![allow(unreachable_pub)]

use std::collections::HashMap;

use vb_core::SlotValue;
use vb_storage::events::JournalEvent;

mod summary;

pub use summary::{diff_event_summary, event_name};
pub struct DiffResult {
    pub events_a: usize,
    pub events_b: usize,
    pub diffs: Vec<serde_json::Value>,
}

pub fn compute_diff(events_a: &[JournalEvent], events_b: &[JournalEvent]) -> DiffResult {
    let len_a = events_a.len();
    let len_b = events_b.len();
    let max_len = len_a.max(len_b);
    let mut diffs: Vec<serde_json::Value> = Vec::new();
    if len_a == 0 && len_b == 0 {
        diffs.push(serde_json::json!({"kind": "missing_run"}));
    }

    for idx in 0..max_len {
        let ev_a = events_a.get(idx);
        let ev_b = events_b.get(idx);
        match (ev_a, ev_b) {
            (Some(a), None) => {
                diffs.push(serde_json::json!({
                    "index": idx,
                    "kind": "only_in_a",
                    "event_a": diff_event_summary(a)
                }));
            }
            (None, Some(b)) => {
                diffs.push(serde_json::json!({
                    "index": idx,
                    "kind": "only_in_b",
                    "event_b": diff_event_summary(b)
                }));
            }
            (Some(a), Some(b)) => {
                if events_differ(a, b) {
                    diffs.push(serde_json::json!({
                        "index": idx,
                        "kind": "changed",
                        "event_a": diff_event_summary(a),
                        "event_b": diff_event_summary(b)
                    }));
                }
            }
            (None, None) => {}
        }
    }

    let steps_a = collect_step_outcomes(events_a);
    let steps_b = collect_step_outcomes(events_b);
    for (step, outcome) in &steps_a {
        match steps_b.get(step) {
            None => {
                diffs.push(serde_json::json!({
                    "kind": "step_missing_in_b",
                    "step": step,
                    "outcome_a": outcome
                }));
            }
            Some(bo) => {
                if outcome != bo {
                    diffs.push(serde_json::json!({
                        "kind": "step_outcome_differs",
                        "step": step,
                        "outcome_a": outcome,
                        "outcome_b": bo
                    }));
                }
            }
        }
    }
    for (step, outcome) in &steps_b {
        if !steps_a.contains_key(step) {
            diffs.push(serde_json::json!({
                "kind": "step_missing_in_a",
                "step": step,
                "outcome_b": outcome
            }));
        }
    }

    let slots_a = collect_slot_values(events_a);
    let slots_b = collect_slot_values(events_b);
    for (slot, va) in &slots_a {
        match slots_b.get(slot) {
            None => {
                diffs.push(serde_json::json!({
                    "kind": "slot_missing_in_b",
                    "slot": slot,
                    "value_a": va
                }));
            }
            Some(vb) => {
                if va != vb {
                    diffs.push(serde_json::json!({
                        "kind": "slot_value_differs",
                        "slot": slot,
                        "value_a": va,
                        "value_b": vb
                    }));
                }
            }
        }
    }
    for (slot, vb) in &slots_b {
        if !slots_a.contains_key(slot) {
            diffs.push(serde_json::json!({
                "kind": "slot_missing_in_a",
                "slot": slot,
                "value_b": vb
            }));
        }
    }

    DiffResult {
        events_a: len_a,
        events_b: len_b,
        diffs,
    }
}

pub fn events_differ(a: &JournalEvent, b: &JournalEvent) -> bool {
    match (a, b) {
        (
            JournalEvent::StepSucceeded {
                step: sa,
                output: oa,
                ..
            },
            JournalEvent::StepSucceeded {
                step: sb,
                output: ob,
                ..
            },
        ) => sa != sb || oa != ob,
        (
            JournalEvent::StepStarted { step: sa, .. },
            JournalEvent::StepStarted { step: sb, .. },
        ) => sa != sb,
        (
            JournalEvent::ActionScheduled {
                step: sa,
                action: aa,
                ..
            },
            JournalEvent::ActionScheduled {
                step: sb,
                action: ab,
                ..
            },
        ) => sa != sb || aa != ab,
        (
            JournalEvent::ActionCompletedEvent {
                step: sa,
                action: aa,
                ..
            },
            JournalEvent::ActionCompletedEvent {
                step: sb,
                action: ab,
                ..
            },
        ) => sa != sb || aa != ab,
        (
            JournalEvent::ActionFailedEvent {
                step: sa,
                action: aa,
                ..
            },
            JournalEvent::ActionFailedEvent {
                step: sb,
                action: ab,
                ..
            },
        ) => sa != sb || aa != ab,
        (
            JournalEvent::SlotWrittenEvent {
                slot: sa,
                value: va,
                ..
            },
            JournalEvent::SlotWrittenEvent {
                slot: sb,
                value: vb,
                ..
            },
        ) => sa != sb || va != vb,
        (
            JournalEvent::RunFinished {
                result: ra,
                attempt: aa,
                ..
            },
            JournalEvent::RunFinished {
                result: rb,
                attempt: ab,
                ..
            },
        ) => ra != rb || aa != ab,

        (
            JournalEvent::RunCancelled { reason: ra, .. },
            JournalEvent::RunCancelled { reason: rb, .. },
        ) => ra != rb,

        (
            JournalEvent::RunFailedEvent { attempt: aa, .. },
            JournalEvent::RunFailedEvent { attempt: ab, .. },
        ) => aa != ab,
        (
            JournalEvent::RunKilled { attempt: aa, .. },
            JournalEvent::RunKilled { attempt: ab, .. },
        ) => aa != ab,

        (
            JournalEvent::StepFailed {
                step: sa,
                attempt: aa,
                ..
            },
            JournalEvent::StepFailed {
                step: sb,
                attempt: ab,
                ..
            },
        ) => sa != sb || aa != ab,
        (
            JournalEvent::RetryTimerScheduled {
                step: sa,
                attempt: aa,
                timer: ta,
                ..
            },
            JournalEvent::RetryTimerScheduled {
                step: sb,
                attempt: ab,
                timer: tb,
                ..
            },
        ) => sa != sb || aa != ab || ta != tb,
        (
            JournalEvent::WaitScheduledEvent {
                step: sa,
                attempt: aa,
                ..
            },
            JournalEvent::WaitScheduledEvent {
                step: sb,
                attempt: ab,
                ..
            },
        ) => sa != sb || aa != ab,
        (
            JournalEvent::AskScheduledEvent {
                step: sa,
                attempt: aa,
                ..
            },
            JournalEvent::AskScheduledEvent {
                step: sb,
                attempt: ab,
                ..
            },
        ) => sa != sb || aa != ab,
        (
            JournalEvent::AskTimedOutEvent {
                step: sa,
                attempt: aa,
                ..
            },
            JournalEvent::AskTimedOutEvent {
                step: sb,
                attempt: ab,
                ..
            },
        ) => sa != sb || aa != ab,
        _ => event_name(a) != event_name(b),
    }
}

pub fn collect_step_outcomes(events: &[JournalEvent]) -> HashMap<u16, String> {
    let mut outcomes = HashMap::new();
    for event in events {
        match event {
            JournalEvent::StepSucceeded { step, output, .. } => {
                outcomes.insert(step.get(), format!("succeeded(output={})", output.get()));
            }
            JournalEvent::ActionFailedEvent { step, action, .. } => {
                outcomes.insert(step.get(), format!("failed(action={})", action.get()));
            }
            JournalEvent::ActionCompletedEvent { step, action, .. } => {
                outcomes.insert(
                    step.get(),
                    format!("action_completed(action={})", action.get()),
                );
            }
            _ => {}
        }
    }
    outcomes
}

/// Whether a slot value must stay out of printed output. The journal's own taint decides:
/// a value derived from a secret is hidden, and so is an envelope that cannot be read.
/// An event with no envelope carries no taint, so its value is shown as before.
#[must_use]
pub fn slot_value_is_hidden(extra: Option<&[u8]>) -> bool {
    match extra.map(vb_storage::decode_slot_written_extra) {
        None => false,
        Some(Ok(vb_storage::DecodedSlotWrittenExtra::Envelope(envelope))) => matches!(
            envelope.taint,
            vb_core::Taint::Secret | vb_core::Taint::DerivedFromSecret
        ),
        Some(_) => true,
    }
}

pub fn collect_slot_values(events: &[JournalEvent]) -> HashMap<u16, String> {
    let mut slots = HashMap::new();
    for event in events {
        if let JournalEvent::SlotWrittenEvent {
            slot, value, extra, ..
        } = event
        {
            let display = match value {
                _ if slot_value_is_hidden(extra.as_deref()) => String::from("[REDACTED]"),
                Some(bytes) => match postcard::from_bytes::<SlotValue>(bytes) {
                    Ok(v) => format!("{v}"),
                    Err(_) => format!("[{} bytes]", bytes.len()),
                },
                None => String::from("none"),
            };
            slots.insert(slot.get(), display);
        }
    }
    slots
}

#[cfg(test)]
#[path = "commands_diff/tests.rs"]
mod tests;
