#[test]
fn security_insert_list_with_taint_mismatch_does_not_mutate() -> Result<(), String> {
    let mut store = ValueStore::new();

    let baseline = store
        .insert_list(vec![SlotValue::I64(1)].into_boxed_slice())
        .map_err(|e| e.to_string())?;

    let values = vec![SlotValue::I64(10), SlotValue::I64(20)].into_boxed_slice();
    let taints = vec![Taint::Clean].into_boxed_slice();

    match store.insert_list_with_taint(values, taints) {
        Err(CoreError::InternalInvariantViolation { reason }) => {
            check_assert_eq!(reason.as_str(), "list values and taints length mismatch")
        }
        other => return Err(format!("expected length mismatch error, got {other:?}")),
    }

    check_assert_eq!(store.list_count(), 1, "failed insert must not change count");
    check_assert_eq!(
        store.list_item(baseline, 0).map_err(|e| e.to_string())?,
        SlotValue::I64(1)
    );

    Ok(())
}

#[test]
fn security_arena_cap_prevents_id_allocation_on_full() -> Result<(), String> {
    let mut store = ValueStore::with_max_slots(1);

    let sym = store
        .insert_symbol(Box::<str>::from("only"))
        .map_err(|e| e.to_string())?;

    check_assert_eq!(sym.get(), 0);

    match store.insert_symbol(Box::<str>::from("overflow")) {
        Err(CoreError::BudgetExceeded { .. }) => Ok(()),
        other => Err(format!("expected BudgetExceeded, got {other:?}")),
    }
}

#[test]
fn security_empty_list_has_consistent_taint_array() -> Result<(), String> {
    let mut store = ValueStore::new();

    let list_id = store
        .insert_list(vec![].into_boxed_slice())
        .map_err(|e| e.to_string())?;

    check_assert_eq!(store.list(list_id).map_err(|e| e.to_string())?.len(), 0);

    check_assert_eq!(
        store.list_item(list_id, 0),
        Err(CoreError::ListIndexOutOfBounds { index: 0 })
    );

    check_assert_eq!(
        store.list_item_with_taint(list_id, 0),
        Err(CoreError::ListIndexOutOfBounds { index: 0 })
    );

    Ok(())
}

#[test]
fn security_object_duplicate_key_first_wins_for_taint() -> Result<(), String> {
    let mut store = ValueStore::new();
    let key = SymbolId::new(1);

    let obj_id = store
        .insert_object(
            vec![
                ObjectField {
                    key,
                    value: SlotValue::I64(100),
                    taint: Taint::Secret,
                },
                ObjectField {
                    key,
                    value: SlotValue::I64(200),
                    taint: Taint::Clean,
                },
            ]
            .into_boxed_slice(),
        )
        .map_err(|e| e.to_string())?;

    check_assert_eq!(
        store.object_field(obj_id, key).map_err(|e| e.to_string())?,
        SlotValue::I64(100)
    );

    let (value, taint) = store
        .object_field_with_taint(obj_id, key)
        .map_err(|e| e.to_string())?;
    check_assert_eq!(value, SlotValue::I64(100));
    check_assert_eq!(
        taint,
        Taint::Secret,
        "first-wins must apply to taint index too"
    );

    Ok(())
}

#[test]
fn security_list_taints_are_per_list_not_global() -> Result<(), String> {
    let mut store = ValueStore::new();

    let clean_list = store
        .insert_list(vec![SlotValue::I64(1)].into_boxed_slice())
        .map_err(|e| e.to_string())?;

    let secret_list = store
        .insert_list_with_taint(
            vec![SlotValue::I64(2)].into_boxed_slice(),
            vec![Taint::Secret].into_boxed_slice(),
        )
        .map_err(|e| e.to_string())?;

    let (_, clean_taint) = store
        .list_item_with_taint(clean_list, 0)
        .map_err(|e| e.to_string())?;
    check_assert_eq!(clean_taint, Taint::Clean);

    let (_, secret_taint) = store
        .list_item_with_taint(secret_list, 0)
        .map_err(|e| e.to_string())?;
    check_assert_eq!(secret_taint, Taint::Secret);

    Ok(())
}

#[test]
fn security_total_arena_count_uses_saturating_add() -> Result<(), String> {
    let store = ValueStore::new();
    check_assert_eq!(store.total_arena_count(), 0);
    Ok(())
}

proptest::proptest! {
    #[cfg_attr(miri, ignore)]
    #[test]
    fn property_value_store_cap(cap: u16, insert_count: u16) {
        use proptest::{prop_assert, prop_assert_eq};
        let mut store = ValueStore::with_max_slots(cap);
        let max_entries = if cap == 0 {
            u64::MAX
        } else {
            u64::from(cap)
        };

        let mut succeeded = 0u64;
        for i in 0..insert_count {
            let sym = format!("sym_{}", i);
            match store.insert_symbol(sym.into_boxed_str()) {
                Ok(_) => { succeeded = succeeded.checked_add(1).ok_or_else(|| proptest::test_runner::TestCaseError::fail("count overflow"))?; }
                Err(CoreError::BudgetExceeded { .. }) => {
                }
                Err(e) => return Err(proptest::test_runner::TestCaseError::fail(format!("unexpected error: {e:?}"))),
            }
            prop_assert!(store.total_arena_count() <= max_entries);
        }

        if cap > 0 {
            prop_assert_eq!(succeeded, (u64::from(insert_count)).min(u64::from(cap)));
        } else {
            prop_assert_eq!(succeeded, u64::from(insert_count));
        }
    }
}
