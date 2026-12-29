use crate::errors::{CoreError, CoreResult};
use crate::ids::{BlobId, ListId, ObjectId, SymbolId};
use crate::value::SlotValue;

use super::ValueStore;

impl ValueStore {
    pub fn deep_size(&self, value: &SlotValue) -> CoreResult<u64> {
        let mut total: u64 = 0;
        let mut visited_symbols: std::collections::HashSet<SymbolId> =
            std::collections::HashSet::new();
        let mut visited_lists: std::collections::HashSet<ListId> = std::collections::HashSet::new();
        let mut visited_objects: std::collections::HashSet<ObjectId> =
            std::collections::HashSet::new();
        let mut visited_blobs: std::collections::HashSet<BlobId> = std::collections::HashSet::new();
        let mut stack: Vec<SlotValue> = vec![*value];
        while let Some(current) = stack.pop() {
            match current {
                SlotValue::Null => {}
                SlotValue::Bool(_) => {
                    total = add_size(total, 1)?;
                }
                SlotValue::I64(_) | SlotValue::F64(_) => {
                    total = add_size(total, 8)?;
                }
                SlotValue::Symbol(id) => {
                    if visited_symbols.insert(id) {
                        let len = self.symbol(id)?.len();
                        total = add_size(total, len_to_u64(len)?)?;
                    }
                }
                SlotValue::Blob(id) => {
                    if visited_blobs.insert(id) {
                        let len = self.blob(id)?.len();
                        total = add_size(total, len_to_u64(len)?)?;
                    }
                }
                SlotValue::List(id) => {
                    if visited_lists.insert(id) {
                        for item in self.list(id)? {
                            stack.push(*item);
                        }
                    }
                }
                SlotValue::Object(id) => {
                    if visited_objects.insert(id) {
                        for field in self.object(id)? {
                            stack.push(SlotValue::Symbol(field.key));
                            stack.push(field.value);
                        }
                    }
                }
            }
        }
        Ok(total)
    }
}

fn add_size(total: u64, addend: u64) -> CoreResult<u64> {
    total
        .checked_add(addend)
        .ok_or(CoreError::ResourceLimitExceeded {
            resource: "result_bytes",
        })
}

fn len_to_u64(len: usize) -> CoreResult<u64> {
    u64::try_from(len).map_err(|_| CoreError::ResourceLimitExceeded {
        resource: "result_bytes",
    })
}

#[cfg(test)]
proptest::proptest! {
    #[test]
    fn byte_totals_and_lengths(a: u64, b: u64, len: usize) {
        let sum = u128::from(a).checked_add(u128::from(b))
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("u64 sum exceeded u128"))?;
        let expected = u64::try_from(sum).ok();
        let wide = u128::try_from(len)?;
        proptest::prop_assert_eq!(add_size(a, b).ok(), expected);
        proptest::prop_assert_eq!(u128::from(len_to_u64(len)?), wide);
        proptest::prop_assert_eq!(u128::from(super::checked_len_to_u64(len)), wide);
    }
}
