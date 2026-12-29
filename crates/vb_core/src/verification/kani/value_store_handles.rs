use crate::ids::BlobId;
use crate::{CoreError, ValueStore};

#[kani::proof]
// One arbitrary Unicode scalar encodes to one through four bytes.
#[kani::unwind(5)]
fn symbol_handle_valid_after_insert() {
    let mut buffer = [0; 4];
    let scalar: char = kani::any();
    let text: &str = scalar.encode_utf8(&mut buffer);
    let mut store = core::mem::ManuallyDrop::new(ValueStore::new());
    let Ok(id) = store.insert_symbol(text) else {
        panic!("bounded symbol rejected by empty store")
    };
    let Ok(actual) = store.symbol(id) else {
        panic!("inserted symbol was not accessible")
    };
    assert!(actual == text);
    kani::cover!(text.len() == 4, "four-byte scalar");
    kani::cover!(text.len() == 1, "ASCII");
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
// At most two insertions and nine bytes in "max_slots", plus loop exit.
#[kani::unwind(10)]
fn value_store_cap_enforcement_rejects_over_cap() {
    let cap = 1 + kani::any::<u16>() % 2;
    let mut store = core::mem::ManuallyDrop::new(ValueStore::with_max_slots(cap));
    for _ in 0..cap {
        assert!(store.insert_symbol("x").is_ok());
    }
    assert!(store.total_arena_count() == u64::from(cap));
    let error = core::mem::ManuallyDrop::new(store.insert_symbol("overflow"));
    assert!(
        matches!(&*error, Err(CoreError::BudgetExceeded { budget, limit }) if *limit == u64::from(cap) && *budget == "max_slots")
    );
    assert!(store.total_arena_count() == u64::from(cap));
    kani::cover!(cap == 2, "two insertions accepted");
}
