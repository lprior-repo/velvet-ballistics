#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use super::environment::{expect_bool, expect_list};
use crate::{ExprError, ExprResult};
use vb_core::value::join_taint;
use vb_core::value_store::ValueStore;
use vb_core::{BlobId, ListId, ObjectId, SlotValue, SymbolId, Taint};

#[derive(PartialEq, Eq, Hash)]
enum UniqueKey {
    Null,
    Bool(bool),
    I64(i64),
    F64Bits(u64),
    Symbol(SymbolId),
    List(ListId),
    Object(ObjectId),
    Blob(BlobId),
}

fn unique_key(value: SlotValue) -> Option<UniqueKey> {
    match value {
        SlotValue::Null => Some(UniqueKey::Null),
        SlotValue::Bool(v) => Some(UniqueKey::Bool(v)),
        SlotValue::I64(v) => Some(UniqueKey::I64(v)),
        SlotValue::F64(v) => {
            let bits = v.get().to_bits();
            let canonical = if bits == (-0.0_f64).to_bits() {
                0.0_f64.to_bits()
            } else {
                bits
            };
            Some(UniqueKey::F64Bits(canonical))
        }
        SlotValue::Symbol(id) => Some(UniqueKey::Symbol(id)),
        SlotValue::List(id) => Some(UniqueKey::List(id)),
        SlotValue::Object(id) => Some(UniqueKey::Object(id)),
        SlotValue::Blob(id) => Some(UniqueKey::Blob(id)),
        _ => None,
    }
}

pub(super) fn eval_append_tainted(
    list: &SlotValue,
    item: &SlotValue,
    taint: Taint,
    condition: Option<&SlotValue>,
    store: &mut ValueStore,
) -> ExprResult<SlotValue> {
    let list_id = expect_list(*list)?;
    let append = match condition {
        Some(flag) => expect_bool(*flag)?,
        None => true,
    };
    store
        .list(list_id)
        .map_err(|_| ExprError::InvalidReference {
            reference: format!("list:{list_id:?}"),
        })?;
    let (values, taints) = store
        .prepare_list_append(list_id, append.then_some((*item, taint)))
        .map_err(|_| ExprError::IntegerOverflow)?;
    let result = store
        .insert_list_with_taint(values, taints)
        .map_err(|_| ExprError::IntegerOverflow)?;
    Ok(SlotValue::List(result))
}

pub(super) fn eval_helper_append_with_store(
    list: &SlotValue,
    item: &SlotValue,
    store: &mut ValueStore,
) -> ExprResult<SlotValue> {
    eval_append_tainted(list, item, Taint::Clean, None, store)
}

pub(super) fn eval_helper_append_if_with_store(
    list: &SlotValue,
    item: &SlotValue,
    condition: &SlotValue,
    store: &mut ValueStore,
) -> ExprResult<SlotValue> {
    eval_append_tainted(list, item, Taint::Clean, Some(condition), store)
}

pub(super) fn eval_helper_unique_with_store(
    value: &SlotValue,
    store: &mut ValueStore,
) -> ExprResult<SlotValue> {
    let list_id = expect_list(*value)?;
    let entries =
        store
            .list_items_with_taint(list_id)
            .map_err(|_| ExprError::InvalidReference {
                reference: format!("list:{list_id:?}"),
            })?;
    let len = entries.len();
    let mut values = Vec::new();
    let mut taints = Vec::new();
    let mut seen: HashMap<UniqueKey, usize> = HashMap::new();
    values
        .try_reserve_exact(len)
        .map_err(|_| ExprError::IntegerOverflow)?;
    taints
        .try_reserve_exact(len)
        .map_err(|_| ExprError::IntegerOverflow)?;
    seen.try_reserve(len)
        .map_err(|_| ExprError::IntegerOverflow)?;
    for (item, taint) in entries {
        if let Some(key) = unique_key(item) {
            match seen.entry(key) {
                Entry::Occupied(entry) => {
                    if let Some(target) = taints.get_mut(*entry.get()) {
                        *target = join_taint(*target, taint);
                    }
                }
                Entry::Vacant(entry) => {
                    let index = values.len();
                    values.push(item);
                    taints.push(taint);
                    entry.insert(index);
                }
            }
        } else if let Some(index) = values.iter().position(|existing| *existing == item) {
            if let Some(target) = taints.get_mut(index) {
                *target = join_taint(*target, taint);
            }
        } else {
            values.push(item);
            taints.push(taint);
        }
    }
    let result = store
        .insert_list_with_taint(values.into_boxed_slice(), taints.into_boxed_slice())
        .map_err(|_| ExprError::IntegerOverflow)?;
    Ok(SlotValue::List(result))
}
