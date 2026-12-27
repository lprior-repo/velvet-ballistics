#![forbid(unsafe_code)]

use super::charge::{entry_bytes, height_over, within};
use super::{ObjectField, ValueStore, checked_len_to_u64};
use crate::errors::{CoreError, CoreResult};
use crate::limits::{MAX_VALUE_DEPTH, MAX_VALUE_EDGES, MAX_VALUE_STORE_BYTES};
use crate::value::SlotValue;

// Upper bounds for this build: an entry's payload, its arena slots at twice
// their size for a growing vector, its indexes and its allocator headers.
const ENTRY_BYTES: u64 = 192;
const LIST_ITEM_BYTES: u64 = 17;
const OBJECT_ENTRY_BYTES: u64 = 512;
const OBJECT_FIELD_BYTES: u64 = 176;

/// What the values of one run hold, kept exact by every insert.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Usage {
    bytes: u64,
    edges: u64,
    longest_list: u64,
    list_heights: Vec<u32>,
    object_heights: Vec<u32>,
}

/// The usage after one more entry, checked before the entry exists.
#[derive(Debug, Clone, Copy)]
pub(super) struct Charge {
    bytes: u64,
    edges: u64,
    height: u32,
}

#[must_use]
pub fn text_bytes(len: usize) -> u64 {
    entry_bytes(ENTRY_BYTES, checked_len_to_u64(len), 1)
}

#[must_use]
pub fn list_bytes(items: usize) -> u64 {
    entry_bytes(ENTRY_BYTES, checked_len_to_u64(items), LIST_ITEM_BYTES)
}

#[must_use]
pub fn object_bytes(fields: usize) -> u64 {
    entry_bytes(
        OBJECT_ENTRY_BYTES,
        checked_len_to_u64(fields),
        OBJECT_FIELD_BYTES,
    )
}

/// The total after `added` more bytes, refused past the bound of one run.
pub(crate) fn checked_store_bytes(used: u64, added: u64) -> CoreResult<u64> {
    within(used, added, MAX_VALUE_STORE_BYTES).ok_or(CoreError::BudgetExceeded {
        budget: "value_store_bytes",
        limit: MAX_VALUE_STORE_BYTES,
    })
}

impl Usage {
    pub(super) const fn new() -> Self {
        Self {
            bytes: 0,
            edges: 0,
            longest_list: 0,
            list_heights: Vec::new(),
            object_heights: Vec::new(),
        }
    }

    pub(super) const fn restored(
        bytes: u64,
        edges: u64,
        longest_list: u64,
        list_heights: Vec<u32>,
        object_heights: Vec<u32>,
    ) -> Self {
        Self {
            bytes,
            edges,
            longest_list,
            list_heights,
            object_heights,
        }
    }

    /// The charge of a list, or the refusal that its insert must return.
    pub(super) fn charge_list(&self, values: &[SlotValue]) -> CoreResult<Charge> {
        let children = values.iter().copied();
        self.charge(
            list_bytes(values.len()),
            checked_len_to_u64(values.len()),
            children,
        )
    }

    pub(super) fn charge_object(&self, fields: &[ObjectField]) -> CoreResult<Charge> {
        let edges = checked_len_to_u64(fields.len()).saturating_mul(2);
        let children = fields.iter().map(|field| field.value);
        self.charge(object_bytes(fields.len()), edges, children)
    }

    pub(super) fn charge_text(&self, len: usize) -> CoreResult<Charge> {
        self.charge(text_bytes(len), 0, core::iter::empty())
    }

    fn charge(
        &self,
        bytes: u64,
        edges: u64,
        children: impl Iterator<Item = SlotValue>,
    ) -> CoreResult<Charge> {
        let bytes = checked_store_bytes(self.bytes, bytes)?;
        let edges =
            within(self.edges, edges, MAX_VALUE_EDGES).ok_or(CoreError::BudgetExceeded {
                budget: "value_edges",
                limit: MAX_VALUE_EDGES,
            })?;
        let deepest = children.map(|value| self.height(value)).max().unwrap_or(0);
        let height = height_over(deepest, MAX_VALUE_DEPTH).ok_or(CoreError::BudgetExceeded {
            budget: "value_depth",
            limit: u64::from(MAX_VALUE_DEPTH),
        })?;
        Ok(Charge {
            bytes,
            edges,
            height,
        })
    }

    // Values come from inserts of this store, so a container always has a height.
    fn height(&self, value: SlotValue) -> u32 {
        let (heights, index) = match value {
            SlotValue::List(id) => (&self.list_heights, id.get()),
            SlotValue::Object(id) => (&self.object_heights, id.get()),
            _ => return 0,
        };
        usize::try_from(index)
            .ok()
            .and_then(|index| heights.get(index).copied())
            .unwrap_or(0)
    }

    pub(super) fn reserve_list(&mut self) -> CoreResult<()> {
        reserve_one(&mut self.list_heights)
    }

    pub(super) fn reserve_object(&mut self) -> CoreResult<()> {
        reserve_one(&mut self.object_heights)
    }

    pub(super) fn add_list(&mut self, items: usize, charge: Charge) {
        self.longest_list = self.longest_list.max(checked_len_to_u64(items));
        self.list_heights.push(charge.height);
        self.add(charge);
    }

    pub(super) fn add_object(&mut self, charge: Charge) {
        self.object_heights.push(charge.height);
        self.add(charge);
    }

    pub(super) fn add(&mut self, charge: Charge) {
        self.bytes = charge.bytes;
        self.edges = charge.edges;
    }
}

pub(super) fn reserve_one<T>(entries: &mut Vec<T>) -> CoreResult<()> {
    entries
        .try_reserve(1)
        .map_err(|_| CoreError::AllocationFailed)
}

impl ValueStore {
    /// Upper bound for the memory that this store's entries hold.
    #[must_use]
    pub const fn used_bytes(&self) -> u64 {
        self.usage.bytes
    }

    /// Items of the longest list ever stored.
    #[must_use]
    pub const fn longest_list(&self) -> u64 {
        self.usage.longest_list
    }

    #[must_use]
    pub const fn used_edges(&self) -> u64 {
        self.usage.edges
    }
}

#[cfg(test)]
mod tests;
