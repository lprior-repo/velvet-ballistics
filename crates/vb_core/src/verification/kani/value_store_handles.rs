use crate::ids::BlobId;
use crate::{CoreError, ValueStore};

#[kani::proof]
// UTF-8 validation and byte equality inspect at most 16 bytes plus loop exit.
#[kani::unwind(17)]
fn symbol_handle_valid_after_insert() {
    let bytes: [u8; 16] = kani::any();
    let len = usize::from(kani::any::<u8>() % 17);
    // Every valid &str up to 16 bytes occurs. Never split a code point.
    if let Ok(text) = core::str::from_utf8(&bytes[..len]) {
        let mut store = ValueStore::new();
        let Ok(id) = store.insert_symbol(text) else {
            panic!("bounded symbol rejected by empty store")
        };
        assert!(matches!(store.symbol(id), Ok(actual) if actual == text));
    }
}

#[kani::proof]
// The store has no elements and BlobOutOfBounds owns only the ID.
#[kani::unwind(1)]
fn invalid_blob_handle_never_panics() {
    let store = ValueStore::new();
    let id = BlobId::new(kani::any());
    assert!(matches!(store.blob(id), Err(CoreError::BlobOutOfBounds { blob }) if blob == id));
}

#[kani::proof]
// At most eight insertions and nine bytes in "max_slots", plus loop exit.
#[kani::unwind(10)]
fn value_store_cap_enforcement_rejects_over_cap() {
    let cap = 1 + kani::any::<u16>() % 8;
    let mut store = ValueStore::with_max_slots(cap);
    for _ in 0..cap {
        assert!(store.insert_symbol("x").is_ok());
    }
    assert_eq!(store.total_arena_count(), u64::from(cap));
    assert!(matches!(
        store.insert_symbol("overflow"),
        Err(CoreError::BudgetExceeded { budget: "max_slots", limit }) if limit == u64::from(cap)
    ));
}
