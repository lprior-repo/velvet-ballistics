use super::{
    ValueStore,
    lists::{list_index, validate_list_len},
};
use crate::value::join_taint;
use crate::value_store::value_bounds;
use crate::{CoreError, CoreResult, ListId, SlotValue, Taint};
use std::collections::HashMap;

type ListPayload = (Box<[SlotValue]>, Box<[Taint]>);

impl ValueStore {
    pub fn list_items_with_taint(
        &self,
        id: ListId,
    ) -> CoreResult<impl ExactSizeIterator<Item = (SlotValue, Taint)> + '_> {
        let values = self.list(id)?;
        let taints =
            self.list_taints
                .get(list_index(id)?)
                .ok_or(CoreError::InternalInvariantViolation {
                    reason: "list taints missing".into(),
                })?;
        if !value_bounds::paired(values.len(), taints.len()) {
            return Err(CoreError::InternalInvariantViolation {
                reason: "list values and taints length mismatch".into(),
            });
        }
        Ok(values.iter().copied().zip(taints.iter().copied()))
    }
    pub fn prepare_list_append(
        &self,
        id: ListId,
        item: Option<(SlotValue, Taint)>,
    ) -> CoreResult<ListPayload> {
        let entries = self.list_items_with_taint(id)?;
        let len = entries
            .len()
            .checked_add(usize::from(item.is_some()))
            .ok_or(CoreError::AllocationFailed)?;
        validate_list_len(len)?;
        let mut values = Vec::new();
        let mut taints = Vec::new();
        values
            .try_reserve_exact(len)
            .map_err(|_| CoreError::AllocationFailed)?;
        taints
            .try_reserve_exact(len)
            .map_err(|_| CoreError::AllocationFailed)?;
        for (value, taint) in entries.chain(item) {
            values.push(value);
            taints.push(taint);
        }
        Ok((values.into_boxed_slice(), taints.into_boxed_slice()))
    }
    pub fn prepare_list_unique(&self, id: ListId) -> CoreResult<ListPayload> {
        let entries = self.list_items_with_taint(id)?;
        let mut values = Vec::new();
        let mut taints = Vec::new();
        values
            .try_reserve_exact(entries.len())
            .map_err(|_| CoreError::AllocationFailed)?;
        taints
            .try_reserve_exact(entries.len())
            .map_err(|_| CoreError::AllocationFailed)?;
        let mut kept = HashMap::new();
        kept.try_reserve(entries.len())
            .map_err(|_| CoreError::AllocationFailed)?;
        for (value, taint) in entries {
            let position = *kept.entry(identity(value)).or_insert(values.len());
            if let Some(target) = taints.get_mut(position) {
                *target = join_taint(*target, taint);
            } else {
                values.push(value);
                taints.push(taint);
            }
        }
        Ok((values.into_boxed_slice(), taints.into_boxed_slice()))
    }
    pub fn list_contains_with_taint(
        &self,
        id: ListId,
        needle: SlotValue,
    ) -> CoreResult<(bool, Taint)> {
        let mut taint = Taint::Clean;
        for (value, item_taint) in self.list_items_with_taint(id)? {
            taint = join_taint(taint, item_taint);
            if value == needle {
                return Ok((true, taint));
            }
        }
        Ok((false, taint))
    }
}

/// Equal keys for equal values. Both zeros are equal as numbers, so they share one.
fn identity(value: SlotValue) -> (u8, u64) {
    match value {
        SlotValue::Null => (0, 0),
        SlotValue::Bool(flag) => (1, u64::from(flag)),
        SlotValue::I64(number) => (2, u64::from_ne_bytes(number.to_ne_bytes())),
        SlotValue::F64(number) => (3, (number.get() + 0.0).to_bits()),
        SlotValue::Symbol(id) => (4, u64::from(id.get())),
        SlotValue::List(id) => (5, u64::from(id.get())),
        SlotValue::Object(id) => (6, u64::from(id.get())),
        SlotValue::Blob(id) => (7, id.get()),
    }
}

#[cfg(test)]
mod tests;
