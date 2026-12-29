use super::{LIST_ITEM_BYTES, OBJECT_FIELD_BYTES, list_bytes, object_bytes, text_bytes};
use crate::errors::CoreError;
use crate::limits::{
    MAX_BLOB_BYTES_PER_VALUE, MAX_LIST_ITEMS_PER_VALUE, MAX_VALUE_DEPTH, MAX_VALUE_EDGES,
    MAX_VALUE_STORE_BYTES,
};
use crate::value::{SlotValue, Taint};
use crate::value_store::{ObjectField, ValueStore};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn refusal(budget: &'static str, limit: u64) -> CoreError {
    CoreError::BudgetExceeded { budget, limit }
}

fn restores_equal(store: &ValueStore) -> TestResult {
    check_assert_eq!(
        &ValueStore::from_checkpoint_v1(store.checkpoint_v1())?,
        store
    );
    Ok(())
}

#[test]
fn charges_cover_the_size_of_the_stored_types() {
    let item = size_of::<SlotValue>() + size_of::<Taint>();
    assert!(u64::try_from(item).is_ok_and(|item| item <= LIST_ITEM_BYTES));
    // The field, then both indexes at twice their size: a hash, the key, the
    // value and two table positions with a control byte each.
    let value_bucket = 8 + size_of::<(crate::SymbolId, SlotValue)>().next_multiple_of(8);
    let taint_bucket = 8 + size_of::<(crate::SymbolId, Taint)>().next_multiple_of(8);
    let field = size_of::<ObjectField>() + 2 * (value_bucket + taint_bucket) + 2 * 2 * 9;
    assert!(
        u64::try_from(field).is_ok_and(|field| field <= OBJECT_FIELD_BYTES),
        "{field}"
    );
}

#[test]
fn a_store_measures_itself_as_its_checkpoint_does() -> TestResult {
    let mut store = ValueStore::with_max_slots(16);
    let key = store.insert_symbol("name")?;
    let list = store.insert_list(vec![SlotValue::I64(1), SlotValue::Symbol(key)])?;
    let object = store.insert_object(vec![ObjectField::clean(key, SlotValue::List(list))])?;
    store.insert_list_with_taint(
        Box::from([SlotValue::Object(object)]),
        Box::from([Taint::Secret]),
    )?;
    store.insert_blob(vec![0_u8; 5])?;
    let bytes = text_bytes(4) + list_bytes(2) + object_bytes(1) + list_bytes(1) + text_bytes(5);
    check_assert_eq!((store.used_bytes(), store.used_edges()), (bytes, 5));
    restores_equal(&store)
}

#[test]
fn bytes_are_refused_at_the_bound_and_the_store_keeps_its_state() -> TestResult {
    let mut store = ValueStore::new();
    let entry = text_bytes(0);
    let first = MAX_BLOB_BYTES_PER_VALUE;
    store.insert_blob(vec![0_u8; first])?;
    let left = MAX_VALUE_STORE_BYTES - store.used_bytes();
    let exact = usize::try_from(left - entry).unwrap_or(0);
    let before = store.clone();
    let refused = refusal("value_store_bytes", MAX_VALUE_STORE_BYTES);
    check_assert_eq!(
        store.insert_blob(vec![0_u8; exact + 1]),
        Err(refused.clone())
    );
    check_assert_eq!(store, before);
    store.insert_blob(vec![0_u8; exact])?;
    check_assert_eq!(store.used_bytes(), MAX_VALUE_STORE_BYTES);
    restores_equal(&store)?;
    let full = store.clone();
    check_assert_eq!(store.insert_blob(Vec::new()), Err(refused.clone()));
    check_assert_eq!(store.insert_symbol(""), Err(refused.clone()));
    check_assert_eq!(store.insert_list(Vec::new()), Err(refused.clone()));
    check_assert_eq!(store.insert_object(Vec::new()), Err(refused.clone()));
    check_assert_eq!(store, full);
    let mut stored = store.checkpoint_v1();
    stored.symbols.push(Box::from(""));
    check_assert_eq!(ValueStore::from_checkpoint_v1(stored), Err(refused));
    Ok(())
}

#[test]
fn depth_is_refused_live_exactly_where_recovery_refuses_it() -> TestResult {
    for object in [false, true] {
        let mut store = ValueStore::new();
        let key = store.insert_symbol("k")?;
        let mut last = SlotValue::Null;
        for _ in 0..MAX_VALUE_DEPTH {
            last = if object {
                SlotValue::Object(store.insert_object(vec![ObjectField::clean(key, last)])?)
            } else {
                SlotValue::List(store.insert_list(vec![last])?)
            };
        }
        restores_equal(&store)?;
        let before = store.clone();
        let refused = refusal("value_depth", u64::from(MAX_VALUE_DEPTH));
        check_assert_eq!(store.insert_list(vec![last]), Err(refused.clone()));
        let field = vec![ObjectField::clean(key, last)];
        check_assert_eq!(store.insert_object(field), Err(refused.clone()));
        check_assert_eq!(store, before);
        let mut stored = store.checkpoint_v1();
        stored.lists.push(Box::from([last]));
        stored.list_taints.push(Box::from([Taint::Clean]));
        check_assert_eq!(ValueStore::from_checkpoint_v1(stored), Err(refused));
    }
    Ok(())
}

#[test]
fn edges_are_refused_live_exactly_where_recovery_refuses_them() -> TestResult {
    let mut store = ValueStore::new();
    let limit = usize::try_from(MAX_VALUE_EDGES).unwrap_or(0);
    let mut left = limit;
    while left > 0 {
        let items = left.min(MAX_LIST_ITEMS_PER_VALUE);
        store.insert_list(vec![SlotValue::Null; items])?;
        left -= items;
    }
    check_assert_eq!(store.used_edges(), MAX_VALUE_EDGES);
    restores_equal(&store)?;
    let refused = refusal("value_edges", MAX_VALUE_EDGES);
    check_assert_eq!(
        store.insert_list(vec![SlotValue::Null]),
        Err(refused.clone())
    );
    let mut stored = store.checkpoint_v1();
    stored.lists.push(Box::from([SlotValue::Null]));
    stored.list_taints.push(Box::from([Taint::Clean]));
    check_assert_eq!(ValueStore::from_checkpoint_v1(stored), Err(refused));
    Ok(())
}
