const CALLS: [&str; 1] = ["shown::of"];

#[path = "crates/vb_runtime/src/runtime/completion_observation.rs"]
mod completion_observation {

fn observe_result(state: &RunState) -> CompletionValueObservation {
    let Some(slot) = crate::shard::helpers::result_slot_for_finished_run(state) else {
        return CompletionValueObservation::Unavailable;
    };
    let clean = state
        .frame
        .read_taint(slot)
        .ok()
        .map(|taint| taint == Taint::Clean);
    let scalar = state.frame.read_slot(slot).ok().and_then(owned_scalar);
    match (shown::of(clean, scalar.is_some()), scalar) {
        (Shown::Value, Some(scalar)) => CompletionValueObservation::Available(scalar),
        (Shown::Restricted, _) => CompletionValueObservation::Restricted,
        _ => CompletionValueObservation::Unavailable,
    }
}

fn owned_scalar(value: &SlotValue) -> Option<OwnedCompletionScalar> {
    match *value {
        SlotValue::Null => Some(OwnedCompletionScalar::Null),
        SlotValue::Bool(value) => Some(OwnedCompletionScalar::Bool(value)),
        SlotValue::I64(value) => Some(OwnedCompletionScalar::I64(value)),
        SlotValue::F64(value) => Some(OwnedCompletionScalar::F64(value)),
        _ => None,
    }
}
}
