#![forbid(unsafe_code)]

use crate::errors::EngineError;
use crate::ids::{ListId, ObjectId, SlotIdx, SymbolId};
use crate::value::{SlotValue, Taint, join_taint};
use crate::value_store::{ObjectField, ValueStore};

fn next_object_field_index(index: usize) -> Result<usize, EngineError> {
    index
        .checked_add(1)
        .ok_or(EngineError::InternalInvariantViolation {
            reason: "build_object field index overflow".into(),
        })
}

pub(crate) fn build_object_with_taint(
    store: &mut ValueStore,
    run: &crate::RunFrame,
    fields: &[(SymbolId, SlotIdx)],
) -> Result<(ObjectId, Taint), EngineError> {
    let (entries, accumulated_taint) = read_object_fields_with_taint(run, fields)?;
    let handle = store.insert_object(entries.into_boxed_slice())?;
    Ok((handle, accumulated_taint))
}

fn read_object_fields_with_taint(
    run: &crate::RunFrame,
    fields: &[(SymbolId, SlotIdx)],
) -> Result<(Vec<ObjectField>, Taint), EngineError> {
    let mut entries = Vec::new();
    entries
        .try_reserve_exact(fields.len())
        .map_err(|_| EngineError::AllocationFailed)?;
    let mut accumulated_taint = Taint::Clean;
    let mut index = 0usize;
    while index < fields.len() {
        let (key, slot) = fields
            .get(index)
            .ok_or(EngineError::InternalInvariantViolation {
                reason: "build_object field index checked by loop bound".into(),
            })?;
        let (entry, slot_taint) = read_object_field_with_taint(run, *key, *slot)?;
        accumulated_taint = join_taint(accumulated_taint, slot_taint);
        entries.push(entry);
        index = next_object_field_index(index)?;
    }
    Ok((entries, accumulated_taint))
}
fn read_object_field_with_taint(
    run: &crate::RunFrame,
    key: SymbolId,
    slot: SlotIdx,
) -> Result<(ObjectField, Taint), EngineError> {
    let value = *run.read_slot(slot)?;
    let slot_taint = run.read_taint(slot)?;
    Ok((
        ObjectField {
            key,
            value,
            taint: slot_taint,
        },
        slot_taint,
    ))
}

pub(crate) fn build_list_with_taint(
    store: &mut ValueStore,
    run: &crate::RunFrame,
    items: &[SlotIdx],
) -> Result<(ListId, Taint), EngineError> {
    let (values, taints, accumulated_taint) = read_list_items_with_taint(run, items)?;
    let handle =
        store.insert_list_with_taint(values.into_boxed_slice(), taints.into_boxed_slice())?;
    Ok((handle, accumulated_taint))
}

fn read_list_items_with_taint(
    run: &crate::RunFrame,
    items: &[SlotIdx],
) -> Result<(Vec<SlotValue>, Vec<Taint>, Taint), EngineError> {
    let mut values = Vec::new();
    values
        .try_reserve_exact(items.len())
        .map_err(|_| EngineError::AllocationFailed)?;
    let mut taints = Vec::new();
    taints
        .try_reserve_exact(items.len())
        .map_err(|_| EngineError::AllocationFailed)?;
    let mut accumulated_taint = Taint::Clean;
    let mut index = 0usize;
    while index < items.len() {
        let slot = list_item_slot(items, index)?;
        let (value, slot_taint) = read_list_item_with_taint(run, slot)?;
        values.push(value);
        taints.push(slot_taint);
        accumulated_taint = join_taint(accumulated_taint, slot_taint);
        index = next_list_item_index(index)?;
    }
    Ok((values, taints, accumulated_taint))
}
fn list_item_slot(items: &[SlotIdx], index: usize) -> Result<SlotIdx, EngineError> {
    items
        .get(index)
        .copied()
        .ok_or(EngineError::InternalInvariantViolation {
            reason: "build_list item index checked by loop bound".into(),
        })
}
fn read_list_item_with_taint(
    run: &crate::RunFrame,
    slot: SlotIdx,
) -> Result<(SlotValue, Taint), EngineError> {
    let value = *run.read_slot(slot)?;
    let slot_taint = run.read_taint(slot)?;
    Ok((value, slot_taint))
}

fn next_list_item_index(index: usize) -> Result<usize, EngineError> {
    index
        .checked_add(1)
        .ok_or(EngineError::InternalInvariantViolation {
            reason: "build_list item index overflow".into(),
        })
}

#[cfg(test)]
#[path = "object_list/tests.rs"]
mod tests;

#[cfg(test)]
proptest::proptest! {
    #[test]
    fn object_and_list_successors(index: usize) {
        for i in [index, 0, usize::MAX] {
            let (value, overflow) = i.overflowing_add(1);
            let next = (!overflow).then_some(value);
            proptest::prop_assert_eq!(next_object_field_index(i).ok(), next);
            proptest::prop_assert_eq!(next_list_item_index(i).ok(), next);
        }
    }
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(48)]
fn list_slot_and_index_boundaries() {
    use crate::errors::InvariantKind;
    let index: usize = kani::any();
    let items = [SlotIdx::new(kani::any()), SlotIdx::new(kani::any())];
    let len = usize::from(kani::any::<u8>() % 3);
    let lookup = list_item_slot(&items[..len], index);
    let correct = match lookup {
        Ok(slot) => index < len && slot == if index == 0 { items[0] } else { items[1] },
        Err(EngineError::InternalInvariantViolation {
            reason: InvariantKind::ListItemIndexCheckedByLoopBound,
        }) => index >= len,
        _ => false,
    };
    kani::assert(
        correct,
        "list lookup preserves slot or rejects invalid index",
    );
    let list = next_list_item_index(index);
    let object = next_object_field_index(index);
    if index == usize::MAX {
        kani::assert(
            matches!(
                list,
                Err(EngineError::InternalInvariantViolation {
                    reason: InvariantKind::ListItemIndexOverflow
                })
            ),
            "list overflow",
        );
        kani::assert(
            matches!(
                object,
                Err(EngineError::InternalInvariantViolation {
                    reason: InvariantKind::ObjectFieldIndexOverflow
                })
            ),
            "object overflow",
        );
    } else {
        kani::assert(matches!(list, Ok(n) if n == index + 1), "list successor");
        kani::assert(
            matches!(object, Ok(n) if n == index + 1),
            "object successor",
        );
    }
    kani::cover!(
        index == 1 && len == 2 && items[0] != items[1],
        "second slot"
    );
    kani::cover!(index == len, "one past end");
    kani::cover!(index == usize::MAX, "overflow");
}
