#![forbid(unsafe_code)]

use crate::errors::{CoreError, CoreResult};
use crate::ids::SymbolId;
use crate::value::{SlotValue, Taint, covers_taint};
use bytes::Bytes;
use indexmap::IndexMap;

pub mod transport;
pub use transport::ValueStoreCheckpointViewV1;
pub use transport::{
    CheckpointShape, CheckpointTransportBudget, CheckpointTransportError, CheckpointWireCursor,
    TransportUsage, preflight_checkpoint,
};

mod checkpoint;
pub use checkpoint::ValueStoreCheckpointV1;
mod arena_cap;
mod blobs;
mod charge;
mod deep_size;
mod insert;
mod list_ops;
mod lists;
mod objects;
mod resolve;
mod symbols;
mod usage;
pub(crate) mod value_bounds;
pub(crate) use blobs::validate_blob_len;
#[cfg(test)]
pub(crate) use blobs::{blob_index, next_blob_id};
pub(crate) use charge::height_over;
pub use charge::within;
pub(crate) use checkpoint::{validate_checkpoint, validate_value_reference};
pub(crate) use lists::validate_list_len;
#[cfg(test)]
pub(crate) use lists::{list_index, next_list_id};
pub use objects::ObjectField;
pub(crate) use objects::validate_object_len;
#[cfg(test)]
pub(crate) use objects::{next_object_id, object_index};
pub(crate) use symbols::validate_symbol_len;
#[cfg(test)]
pub(crate) use symbols::{next_symbol_id, symbol_index};
pub(crate) use usage::checked_store_bytes;
pub use usage::{list_bytes, object_bytes, text_bytes};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ValueStore {
    symbols: Vec<Box<str>>,
    lists: Vec<Box<[SlotValue]>>,
    list_taints: Vec<Box<[Taint]>>,
    objects: Vec<Box<[ObjectField]>>,
    object_field_index: Vec<IndexMap<SymbolId, SlotValue>>,
    object_taint_index: Vec<IndexMap<SymbolId, Taint>>,
    blobs: Vec<Bytes>,
    max_arena_entries: u64,
    usage: usage::Usage,
}

impl ValueStore {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            symbols: Vec::new(),
            lists: Vec::new(),
            list_taints: Vec::new(),
            objects: Vec::new(),
            object_field_index: Vec::new(),
            object_taint_index: Vec::new(),
            blobs: Vec::new(),
            max_arena_entries: 0,
            usage: usage::Usage::new(),
        }
    }

    #[must_use]
    pub fn with_max_slots(max_slots: u16) -> Self {
        Self {
            symbols: Vec::new(),
            lists: Vec::new(),
            list_taints: Vec::new(),
            objects: Vec::new(),
            object_field_index: Vec::new(),
            object_taint_index: Vec::new(),
            blobs: Vec::new(),
            max_arena_entries: u64::from(max_slots),
            usage: usage::Usage::new(),
        }
    }

    #[must_use]
    pub fn symbol_count(&self) -> usize {
        self.symbols.len()
    }

    #[must_use]
    pub fn list_count(&self) -> usize {
        self.lists.len()
    }

    #[must_use]
    pub fn object_count(&self) -> usize {
        self.objects.len()
    }

    #[must_use]
    pub fn blob_count(&self) -> usize {
        self.blobs.len()
    }

    pub fn validate_slot_value_taint(&self, value: SlotValue, claimed: Taint) -> CoreResult<()> {
        let mut pending = vec![(value, claimed)];
        let mut visited = std::collections::HashSet::new();
        while let Some((current, label)) = pending.pop() {
            validate_label(claimed, label)?;
            match current {
                SlotValue::Null | SlotValue::Bool(_) | SlotValue::I64(_) | SlotValue::F64(_) => {}
                SlotValue::Symbol(id) => {
                    self.symbol(id)?;
                }
                SlotValue::Blob(id) => {
                    self.blob(id)?;
                }
                SlotValue::List(id) => {
                    if visited.insert((0_u8, u64::from(id.get()))) {
                        for (item, taint) in self.list_items_with_taint(id)? {
                            pending.push((item, taint));
                        }
                    }
                }
                SlotValue::Object(id) => {
                    if visited.insert((1_u8, u64::from(id.get()))) {
                        for field in self.object(id)? {
                            pending.push((field.value, field.taint));
                        }
                    }
                }
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn total_arena_count(&self) -> u64 {
        let mut total = 0u64;
        total = total.saturating_add(checked_len_to_u64(self.symbols.len()));
        total = total.saturating_add(checked_len_to_u64(self.lists.len()));
        total = total.saturating_add(checked_len_to_u64(self.objects.len()));
        total = total.saturating_add(checked_len_to_u64(self.blobs.len()));
        total
    }

    #[must_use]
    pub const fn max_arena_entries(&self) -> u64 {
        self.max_arena_entries
    }

    fn check_arena_cap(&self) -> CoreResult<()> {
        if arena_cap::has_room(self.total_arena_count(), self.max_arena_entries) {
            return Ok(());
        }
        Err(CoreError::BudgetExceeded {
            budget: "max_slots",
            limit: self.max_arena_entries,
        })
    }
}

fn validate_label(claimed: Taint, stored: Taint) -> CoreResult<()> {
    // Each stored label is a minimum the outer claim must cover.
    if covers_taint(stored, claimed) {
        Ok(())
    } else {
        Err(CoreError::InternalInvariantViolation {
            reason: "slot handle taint exceeds claimed taint".into(),
        })
    }
}

fn checked_len_to_u64(len: usize) -> u64 {
    u64::try_from(len).unwrap_or(u64::MAX)
}

#[cfg(kani)]
#[path = "verification/kani/stored_labels.rs"]
mod stored_labels;

#[cfg(kani)]
mod kani_harnesses {
    fn same_static_str(left: &'static str, right: &'static str) -> bool {
        left.len() == right.len() && core::ptr::eq(left.as_ptr(), right.as_ptr())
    }

    #[kani::proof]
    fn value_store_cap_rejects_insert_with_budget_exceeded_max_slots() {
        let mut store = super::ValueStore::with_max_slots(1);

        match store.insert_blob(bytes::Bytes::new()) {
            Ok(_) => {}
            Err(_) => kani::assert(false, "insert into empty store must succeed"),
        }
        assert!(store.total_arena_count() == 1);

        let result = store.insert_blob(bytes::Bytes::new());
        match &result {
            Err(super::CoreError::BudgetExceeded { budget, limit }) => {
                assert!(same_static_str(budget, "max_slots"));
                assert!(*limit == 1);
            }
            Ok(_) => kani::assert(false, "second insert into capped store must fail"),
            Err(_) => kani::assert(false, "only BudgetExceeded valid here"),
        }
        core::mem::forget(result);
        assert!(store.total_arena_count() == 1);
    }
}

#[cfg(test)]
mod extended_tests;

#[cfg(any(test, kani))]
include!("value_store/tests_and_verification.rs");

#[cfg(test)]
#[path = "value_store/tests.rs"]
mod tests;

#[cfg(test)]
proptest::proptest! {
    #[test]
    fn next_ids_do_not_truncate(length: usize, small: u16) {
        for n in [length, usize::from(small), usize::MAX] {
            let wide = u128::try_from(n)?;
            proptest::prop_assert_eq!(lists::next_list_id(n).ok().map(|id| u128::from(id.get())),
                (wide < (1_u128 << 32)).then_some(wide));
            proptest::prop_assert_eq!(blobs::next_blob_id(n).ok().map(|id| u128::from(id.get())),
                (wide < (1_u128 << 64)).then_some(wide));
        }
    }
}
