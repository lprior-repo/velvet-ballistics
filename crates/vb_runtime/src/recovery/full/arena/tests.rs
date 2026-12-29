use super::{SlotValue, arena_handle_resolves, slot_value_requires_value_store};
use vb_core::ids::{BlobId, ListId, ObjectId, SymbolId};
use vb_core::{FiniteF64, ValueStore};

#[test]
fn inline_values_and_symbols_need_no_arena() {
    let store = ValueStore::new();
    for value in [
        SlotValue::Null,
        SlotValue::Bool(true),
        SlotValue::I64(-1),
        SlotValue::F64(FiniteF64::from_i64(2)),
        SlotValue::Symbol(SymbolId::new(42)),
    ] {
        assert!(!slot_value_requires_value_store(value));
        assert!(arena_handle_resolves(&store, value));
    }
}

#[test]
fn recovered_ids_agree_with_independent_arena_lookups() -> crate::test_assertions::TestResult {
    let mut store = ValueStore::new();
    store.insert_list([])?;
    store.insert_object([])?;
    store.insert_object([])?;
    for raw in [0, 1, 2, u32::MAX] {
        let list = ListId::new(raw);
        let object = ObjectId::new(raw);
        let blob = BlobId::new(u64::from(raw));
        for (value, expected) in [
            (SlotValue::List(list), store.list(list).is_ok()),
            (SlotValue::Object(object), store.object(object).is_ok()),
            (SlotValue::Blob(blob), store.blob(blob).is_ok()),
        ] {
            check_condition!(slot_value_requires_value_store(value));
            check_assert_eq!(arena_handle_resolves(&store, value), expected, "{value:?}");
        }
    }
    let blob = store.insert_blob(vec![1])?;
    check_condition!(arena_handle_resolves(&store, SlotValue::Blob(blob)));
    check_condition!(!arena_handle_resolves(
        &store,
        SlotValue::Blob(BlobId::new(u64::MAX))
    ));
    Ok(())
}

#[test]
fn recovery_checks_both_seed_and_inputs() -> crate::test_assertions::TestResult {
    use super::recovered_arena_handles_resolve as resolves;
    use vb_core::{SlotIdx, Taint};

    let mut seed = crate::recovery::tests::shape_validation_seed();
    let mut store = ValueStore::new();
    let blob = store.insert_blob(vec![1])?;
    let inputs = [(SlotIdx::new(1), SlotValue::Blob(blob), Taint::Clean)];
    check_condition!(resolves(&seed, &[], None));
    check_condition!(!resolves(&seed, &inputs, None));
    check_condition!(resolves(&seed, &inputs, Some(&store)));
    seed.slots = vec![vb_storage::recovery::RecoveredSlotEntry {
        slot: SlotIdx::ZERO,
        value: SlotValue::List(ListId::new(0)),
        taint: Taint::Clean,
    }];
    check_condition!(!resolves(&seed, &[], None));
    check_condition!(!resolves(&seed, &inputs, Some(&store)));
    store.insert_list([])?;
    check_condition!(resolves(&seed, &inputs, Some(&store)));
    Ok(())
}
