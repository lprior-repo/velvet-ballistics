//! Accumulator list maintenance for together fork/join primitives.

use vb_core::errors::EngineError;
use vb_core::frame::RunFrame;
use vb_core::ids::SlotIdx;
use vb_core::value::{SlotValue, join_taint};
use vb_core::value_store::ValueStore;
use vb_core::{ListId, Taint};

use super::super::helpers::expect_list;

pub(super) fn collect_join_result(
    run: &mut RunFrame,
    store: &mut ValueStore,
    accumulator: SlotIdx,
    output: SlotIdx,
) -> Result<(SlotValue, Taint), EngineError> {
    let acc_value = *run.read_slot(accumulator)?;
    let final_list = if matches!(acc_value, SlotValue::List(_)) && output != accumulator {
        let last_result = *run.read_slot(output)?;
        append_to_accumulator(run, store, accumulator, last_result, output)?;
        *run.read_slot(accumulator)?
    } else {
        acc_value
    };
    let acc_taint = run.read_taint(accumulator)?;
    let out_taint = run.read_taint(output)?;
    Ok((final_list, join_taint(acc_taint, out_taint)))
}

/// Reads the current accumulator list from the accumulator slot,
/// appends the given value, and writes the updated list back.
///
/// The accumulator slot must hold a `SlotValue::List`. A new list is
/// allocated in the store containing all existing elements plus the
/// new value, and the updated list handle is written back to the
/// accumulator slot.
pub(super) fn append_to_accumulator(
    run: &mut RunFrame,
    store: &mut ValueStore,
    accumulator: SlotIdx,
    value: SlotValue,
    branch_output: SlotIdx,
) -> Result<(), EngineError> {
    let current = *run.read_slot(accumulator)?;
    let acc_taint = run.read_taint(accumulator)?;
    let branch_taint = run.read_taint(branch_output)?;
    let combined_taint = join_taint(acc_taint, branch_taint);
    let list_id = expect_list(current)?;
    let updated = append_list_value(store, list_id, value, branch_taint)?;
    run.write_slot_with_taint(accumulator, SlotValue::List(updated), combined_taint)?;
    Ok(())
}

fn append_list_value(
    store: &mut ValueStore,
    list_id: ListId,
    value: SlotValue,
    branch_taint: Taint,
) -> Result<ListId, EngineError> {
    let existing = store.list(list_id)?;
    let existing_len = existing.len();
    let new_len = existing_len
        .checked_add(1)
        .ok_or(EngineError::AllocationFailed)?;
    let mut items: Vec<SlotValue> = reserve_vec(new_len)?;
    items.extend_from_slice(existing);
    items.push(value);
    let mut taints = existing_taints(store, list_id, existing_len, new_len)?;
    taints.push(branch_taint);
    store.insert_list_with_taint(items.into_boxed_slice(), taints.into_boxed_slice())
}

fn reserve_vec<T>(len: usize) -> Result<Vec<T>, EngineError> {
    let mut items = Vec::new();
    items
        .try_reserve_exact(len)
        .map_err(|_| EngineError::AllocationFailed)?;
    Ok(items)
}

fn existing_taints(
    store: &ValueStore,
    list_id: ListId,
    existing_len: usize,
    new_len: usize,
) -> Result<Vec<Taint>, EngineError> {
    let mut taints: Vec<Taint> = reserve_vec(new_len)?;
    for index in 0..existing_len {
        let index = u32::try_from(index).map_err(|_| EngineError::AllocationFailed)?;
        let (_, taint) = store.list_item_with_taint(list_id, index)?;
        taints.push(taint);
    }
    Ok(taints)
}
