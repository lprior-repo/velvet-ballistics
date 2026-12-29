//! Replay rows that expose only the event label and numeric identity.
#![forbid(unsafe_code)]

use serde_json::{Value, json};
use vb_core::{ActionId, StepIdx};
use vb_storage::EventSeq;

pub(super) fn step(seq: EventSeq, label: &str, step: StepIdx) -> Value {
    json!({
        "seq": seq.get(),
        "type": label,
        "step": step.get()
    })
}

pub(super) fn action(seq: EventSeq, label: &str, action: ActionId) -> Value {
    json!({
        "seq": seq.get(),
        "type": label,
        "action": action.get()
    })
}

pub(super) fn terminal(seq: EventSeq, label: &str) -> Value {
    json!({
        "seq": seq.get(),
        "type": label
    })
}
