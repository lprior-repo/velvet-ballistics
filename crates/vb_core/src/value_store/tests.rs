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
fn stored_label_is_a_requirement_not_a_claim() {
    use Taint::{Clean, DerivedFromSecret, Random, Secret, TimeDependent};
    let labels = [Clean, Random, TimeDependent, DerivedFromSecret, Secret];
    for (minimum, stored) in labels.into_iter().enumerate() {
        for (actual, claimed) in labels.into_iter().enumerate() {
            let result = super::validate_label(claimed, stored);
            if actual >= minimum {
                assert!(result.is_ok(), "claim {claimed:?} should cover {stored:?}");
            } else {
                assert!(matches!(
                    result,
                    Err(CoreError::InternalInvariantViolation { .. })
                ));
            }
        }
    }
}

#[test]
fn nested_secret_requires_secret_even_through_a_clean_object_field()
-> Result<(), Box<dyn std::error::Error>> {
    let mut store = ValueStore::new();
    let inner =
        store.insert_list_with_taint(Box::new([SlotValue::I64(1)]), Box::new([Taint::Secret]))?;
    let key = store.insert_symbol("nested")?;
    let outer = store.insert_object([ObjectField::clean(key, SlotValue::List(inner))])?;
    let value = SlotValue::Object(outer);
    for claimed in [Taint::Clean, Taint::DerivedFromSecret] {
        check_condition!(matches!(
            store.validate_slot_value_taint(value, claimed),
            Err(CoreError::InternalInvariantViolation { .. })
        ));
    }
    store.validate_slot_value_taint(value, Taint::Secret)?;
    Ok(())
}

#[test]
fn appending_nested_secret_invalidates_only_the_new_clean_claim()
-> Result<(), Box<dyn std::error::Error>> {
    let mut store = ValueStore::new();
    let original = store.insert_list([SlotValue::Bool(false)])?;
    let secret =
        store.insert_list_with_taint(Box::new([SlotValue::I64(7)]), Box::new([Taint::Secret]))?;
    let (values, labels) =
        store.prepare_list_append(original, Some((SlotValue::List(secret), Taint::Clean)))?;
    let extended = SlotValue::List(store.insert_list_with_taint(values, labels)?);
    store.validate_slot_value_taint(SlotValue::List(original), Taint::Clean)?;
    check_condition!(matches!(
        store.validate_slot_value_taint(extended, Taint::Clean),
        Err(CoreError::InternalInvariantViolation { .. })
    ));
    store.validate_slot_value_taint(extended, Taint::Secret)?;
    Ok(())
}

#[path = "tests/payload_charge.rs"]
mod payload_charge;

#[test]
fn symbol_caps_accept_exactly_the_available_slots() -> Result<(), Box<dyn std::error::Error>> {
    for cap in 1_u16..=8 {
        let mut store = ValueStore::with_max_slots(cap);
        for slot in 0..cap {
            let id = store.insert_symbol("x")?;
            check_assert_eq!(store.symbol(id), Ok("x"));
            check_assert_eq!(store.total_arena_count(), u64::from(slot).saturating_add(1));
        }
        let before = store.clone();
        check_condition!(matches!(store.insert_symbol("overflow"),
            Err(CoreError::BudgetExceeded { budget: "max_slots", limit }) if limit == u64::from(cap)));
        check_assert_eq!(before, store);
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
