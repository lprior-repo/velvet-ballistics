use super::{MAX_VALUE_STORE_BYTES, RESOURCE, TestResult, blob, list_bytes, text_bytes};
use vb_core::{
    CoreError, SlotValue, SymbolId, Taint, ValueStore,
    value_store::{ObjectField, object_bytes},
};

#[derive(Clone, Copy, Debug)]
enum Insert {
    Symbol,
    List,
    Tainted,
    Object,
}

impl Insert {
    fn bytes(self) -> u64 {
        match self {
            Self::Symbol => text_bytes(2),
            Self::List | Self::Tainted => list_bytes(2),
            Self::Object => object_bytes(1),
        }
    }

    fn apply(self, store: &mut ValueStore, key: SymbolId) -> TestResult {
        let item = SlotValue::I64(15);
        match self {
            Self::Symbol => {
                let id = store.insert_symbol("ok")?;
                check_assert_eq!(id, SymbolId::new(1));
                check_assert_eq!(store.symbol(id)?, "ok");
            }
            Self::List | Self::Tainted => {
                let values: Box<[SlotValue]> = Box::new([item, SlotValue::Null]);
                let (id, taint) = match self {
                    Self::List => (store.insert_list(values)?, Taint::Clean),
                    _ => (
                        store.insert_list_with_taint(
                            values,
                            Box::new([Taint::Secret, Taint::Clean]),
                        )?,
                        Taint::Secret,
                    ),
                };
                check_assert_eq!(store.list_item_with_taint(id, 0)?, (item, taint));
                check_assert_eq!(
                    store.list_item_with_taint(id, 1)?,
                    (SlotValue::Null, Taint::Clean)
                );
            }
            Self::Object => {
                let field = ObjectField::with_taint(key, item, Taint::Secret);
                let id = store.insert_object([field])?;
                check_assert_eq!(store.object(id)?, &[field]);
                check_assert_eq!(
                    store.object_field_with_taint(id, key)?,
                    (item, Taint::Secret)
                );
            }
        }
        Ok(())
    }
}

/// Keep the real cap. Translate the model's free space into units of this
/// arena's charge, filling the unmodelled prefix with two legal blobs.
pub(super) fn replay(before: u64, asked: u64, outcome: &str, after: u64) -> TestResult {
    for insert in [
        Insert::Symbol,
        Insert::List,
        Insert::Tainted,
        Insert::Object,
    ] {
        let unit = insert.bytes() / asked;
        check_assert_eq!(unit * asked, insert.bytes());
        let used = |held: u64| MAX_VALUE_STORE_BYTES - (3 - held) * unit;
        let mut store = ValueStore::new();
        let key = store.insert_symbol("key")?;
        store.insert_blob(blob(1)?)?;
        let padding = used(before) - store.used_bytes() - text_bytes(0);
        store.insert_blob(vec![0; usize::try_from(padding)?])?;
        check_assert_eq!(store.used_bytes(), used(before));
        let original = store.clone();
        let result = insert.apply(&mut store, key);
        match outcome {
            "Stored" => {
                result?;
                check_assert_eq!(store.total_arena_count(), original.total_arena_count() + 1);
            }
            "Refused" => {
                check_assert_eq!(
                    result
                        .as_ref()
                        .err()
                        .and_then(|error| error.downcast_ref::<CoreError>()),
                    Some(&CoreError::BudgetExceeded {
                        budget: RESOURCE,
                        limit: MAX_VALUE_STORE_BYTES
                    })
                );
                check_condition!(store == original, "{insert:?} published a refused entry");
            }
            _ => return Err(outcome.into()),
        }
        check_assert_eq!(store.used_bytes(), used(after), "{insert:?}");
    }
    Ok(())
}
