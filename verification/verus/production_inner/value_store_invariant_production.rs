//   - `ObjectField::clean`              <- crates/vb_core/src/value_store/objects.rs:15-21
//   - `ObjectField::with_taint`         <- crates/vb_core/src/value_store/objects.rs:24-26
//   - `ValueStore::with_max_slots`      <- crates/vb_core/src/value_store.rs:69-80
//   - `ValueStore::total_arena_count`   <- crates/vb_core/src/value_store.rs:103-110
//   - `ValueStore::max_arena_entries`   <- crates/vb_core/src/value_store.rs:113-115
//   - `ValueStore::check_arena_cap`     <- crates/vb_core/src/value_store.rs:118-129
// DRIFT POLICY: `crates/vb_core/src/value_store.rs:42-129`
//   - `ObjectField::clean`              <- crates/vb_core/src/value_store/objects.rs:15-21
//   - `ObjectField::with_taint`         <- crates/vb_core/src/value_store/objects.rs:24-26
//   - `ValueStore::with_max_slots`      <- crates/vb_core/src/value_store.rs:69-80
//   - `ValueStore::total_arena_count`   <- crates/vb_core/src/value_store.rs:103-110
//   - `ValueStore::max_arena_entries`   <- crates/vb_core/src/value_store.rs:113-115
//   - `ValueStore::check_arena_cap`     <- crates/vb_core/src/value_store.rs:118-129
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

verus! {

// `crates/vb_core/src/value_store.rs:51`. The stub struct carries the
#[derive(Clone, Copy)]
pub struct ValueStoreStub {
    // Mirror of production `pub max_arena_entries: u64` at value_store.rs:51.
    pub max_arena_entries: u64,
    // value_store.rs:103-110.
    pub total_arena_count_field: u64,
}

impl ValueStoreStub {
    // `crates/vb_core/src/value_store.rs:118-129`. Body is
    #[verifier::external]
    pub fn check_arena_cap_stub(self) -> bool {
        if self.max_arena_entries == 0 {
            return true;
        }
        self.total_arena_count_field < self.max_arena_entries
    }
}

}
