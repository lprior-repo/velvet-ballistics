use super::{ObjectField, ValueStore};
use crate::errors::CoreError;
use crate::ids::SymbolId;
use crate::ids::{BlobId, ListId, ObjectId};
use crate::limits::{
    MAX_BLOB_BYTES_PER_VALUE, MAX_LIST_ITEMS_PER_VALUE, MAX_OBJECT_FIELDS_PER_VALUE,
    MAX_SYMBOL_BYTES_PER_VALUE,
};
use crate::value::{SlotValue, Taint};
use bytes::Bytes;

include!("tests/insert_bounds_and_accessors.rs");

include!("tests/adversarial_bdd.rs");

include!("tests/phase2_adversarial_and_arena_cap.rs");

include!("tests/security_regression.rs");

include!("tests/blackhat.rs");

include!("tests/additional_coverage_taint_blob_arena.rs");

include!("tests/additional_coverage_validators_default.rs");

#[test]
fn symbol_caps_accept_exactly_the_available_slots() -> Result<(), CoreError> {
    for cap in 1_u16..=8 {
        let mut store = ValueStore::with_max_slots(cap);
        for slot in 0..cap {
            let id = store.insert_symbol("x")?;
            assert_eq!(store.symbol(id), Ok("x"));
            assert_eq!(store.total_arena_count(), u64::from(slot).saturating_add(1));
        }
        let before = store.clone();
        assert!(matches!(store.insert_symbol("overflow"),
            Err(CoreError::BudgetExceeded { budget: "max_slots", limit }) if limit == u64::from(cap)));
        assert_eq!(before, store);
    }
    Ok(())
}

proptest::proptest! {
    #[test]
    fn symbol_caps_preserve_utf8_prefixes(chars in proptest::collection::vec(proptest::char::any(), 0..=16)) {
        let text: String = chars.into_iter().collect();
        let mut store = ValueStore::new();
        for len in 0..=text.len().min(16) {
            if let Some(prefix) = text.get(..len) {
                let id = store.insert_symbol(prefix).map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
                proptest::prop_assert_eq!(store.symbol(id), Ok(prefix));
            }
        }
    }
}
