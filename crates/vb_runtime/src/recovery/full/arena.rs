#[path = "arena/handle_bounds.rs"]
mod handle_bounds;

use handle_bounds::Value;
use vb_core::value::SlotValue;
use vb_storage::recovery::RecoveryFrameSeed;

pub(super) fn recovered_arena_handles_resolve(
    seed: &RecoveryFrameSeed,
    initial_inputs: &[(vb_core::SlotIdx, vb_core::SlotValue, vb_core::Taint)],
    store: Option<&vb_core::ValueStore>,
) -> bool {
    let mut handles = seed
        .slots
        .iter()
        .map(|entry| entry.value)
        .chain(initial_inputs.iter().map(|(_, value, _)| *value))
        .filter(|value| slot_value_requires_value_store(*value));
    let Some(store) = store else {
        return handles.next().is_none();
    };
    handles.all(|value| arena_handle_resolves(store, value))
}

fn projected(value: SlotValue) -> Value {
    match value {
        SlotValue::Symbol(_) => Value::Symbol,
        SlotValue::List(id) => Value::List(usize::try_from(id.get()).ok()),
        SlotValue::Object(id) => Value::Object(usize::try_from(id.get()).ok()),
        SlotValue::Blob(id) => Value::Blob(usize::try_from(id.get()).ok()),
        _ => Value::Inline,
    }
}

fn slot_value_requires_value_store(value: SlotValue) -> bool {
    handle_bounds::requires_store(projected(value))
}

fn arena_handle_resolves(store: &vb_core::ValueStore, value: SlotValue) -> bool {
    handle_bounds::resolves(
        projected(value),
        store.list_count(),
        store.object_count(),
        store.blob_count(),
    )
}

#[cfg(test)]
mod tests;
