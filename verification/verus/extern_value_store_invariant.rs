//   - `ObjectField`                          <- crates/vb_core/src/value_store/objects.rs:7-11
//   - `ObjectField::clean`                   <- crates/vb_core/src/value_store/objects.rs:15-21
//   - `ObjectField::with_taint`              <- crates/vb_core/src/value_store/objects.rs:24-26
//   - `ValueStore`                           <- crates/vb_core/src/value_store.rs:42-51
//   - `ValueStore::with_max_slots`           <- crates/vb_core/src/value_store.rs:69-80
//   - `ValueStore::insert_symbol`            <- crates/vb_core/src/value_store/insert.rs:14-24
//   - `ValueStore::insert_list`              <- crates/vb_core/src/value_store/insert.rs:26-45
//   - `ValueStore::insert_list_with_taint`   <- crates/vb_core/src/value_store/insert.rs:47-69
//   - `ValueStore::insert_object`            <- crates/vb_core/src/value_store/insert.rs:71-106
//   - `ValueStore::insert_blob`              <- crates/vb_core/src/value_store/insert.rs:108-118
//   - `ValueStore::total_arena_count`        <- crates/vb_core/src/value_store.rs:103-110
//   - `ValueStore::max_arena_entries`        <- crates/vb_core/src/value_store.rs:113-115
//   - `ValueStore::check_arena_cap`          <- crates/vb_core/src/value_store.rs:118-129
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

verus! {

#[path = "production_inner/value_store_invariant_production.rs"]
pub mod prod_src;

#[verifier::external]
fn prod_methods_drift_check() {
    // Reference every field of ValueStoreStub (production crates/vb_core/src/value_store.rs:42-51).
    let _stub = prod_src::ValueStoreStub { max_arena_entries: 0, total_arena_count_field: 0 };

    // (production crates/vb_core/src/value_store.rs:118-129).
    let _ = _stub.check_arena_cap_stub();
}

}
// The production `CoreError` enum at `crates/vb_core/src/errors.rs:271-444`
// ObjectField — mirror of `crates/vb_core/src/value_store/objects.rs:7-26`
// `crates/vb_core/src/value_store/objects.rs:7-11`. Field names and types
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObjectField {
    pub key: MirrorSymbolId,
    pub value: MirrorSlotValue,
    pub taint: MirrorTaint,
}

impl ObjectField {
    // `crates/vb_core/src/value_store/objects.rs:15-21`.
    pub const fn clean(key: MirrorSymbolId, value: MirrorSlotValue) -> Self {
        Self {
            key,
            value,
            taint: MirrorTaint::Clean,
        }
    }

    // `crates/vb_core/src/value_store/objects.rs:24-26`.
    pub const fn with_taint(
        key: MirrorSymbolId,
        value: MirrorSlotValue,
        taint: MirrorTaint,
    ) -> Self {
        Self { key, value, taint }
    }
}


// `crates/vb_core/src/ids/mod.rs:55`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct MirrorSymbolId(pub u32);

impl MirrorSymbolId {
    pub const fn new(value: u32) -> Self {
        Self(value)
    }
    pub const fn get(self) -> u32 {
        self.0
    }
    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }
}

// `crates/vb_core/src/ids/mod.rs:56`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct MirrorListId(pub u32);

impl MirrorListId {
    pub const fn new(value: u32) -> Self {
        Self(value)
    }
    pub const fn get(self) -> u32 {
        self.0
    }
    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }
}

// `ObjectId` `crates/vb_core/src/ids/mod.rs:57`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct MirrorObjectId(pub u32);

impl MirrorObjectId {
    pub const fn new(value: u32) -> Self {
        Self(value)
    }
    pub const fn get(self) -> u32 {
        self.0
    }
    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }
}

// `crates/vb_core/src/ids/mod.rs:58`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct MirrorBlobId(pub u64);

impl MirrorBlobId {
    pub const fn new(value: u64) -> Self {
        Self(value)
    }
    pub const fn get(self) -> u64 {
        self.0
    }
    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }
}


#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MirrorSlotValue {
    I64(i64),
    Bool(bool),
    Null,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MirrorTaint {
    Clean,
    Secret,
    DerivedFromSecret,
}


// limit: u64 }` at `crates/vb_core/src/errors.rs:363-363`. This is the
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MirrorCoreError {
    BudgetExceeded { budget: &'static str, limit: u64 },
}

pub type MirrorCoreResult<T> = Result<T, MirrorCoreError>;

// Mirror ValueStore — `crates/vb_core/src/value_store.rs:42-51`

// `crates/vb_core/src/value_store.rs:42-51`. Field `max_arena_entries`
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MirrorValueStore {
    // `crates/vb_core/src/value_store.rs:51`. Hard cap on total arena
    pub max_arena_entries: u64,
    pub total_arena_count_field: u64,
}

impl MirrorValueStore {
    // `crates/vb_core/src/value_store.rs:69-80`. The body is
    #[allow(dead_code)]
    pub fn with_max_slots(max_slots: u16) -> Self {
        Self {
            max_arena_entries: u64::from(max_slots),
            total_arena_count_field: 0,
        }
    }

    // `crates/vb_core/src/value_store.rs:113-115`. Body returns the
    #[allow(dead_code)]
    pub const fn max_arena_entries(&self) -> u64 {
        self.max_arena_entries
    }

    // `crates/vb_core/src/value_store.rs:103-110`. Body returns the
    #[allow(dead_code)]
    pub fn total_arena_count(&self) -> u64 {
        self.total_arena_count_field
    }

    // `crates/vb_core/src/value_store.rs:118-129`. Body is
    #[allow(dead_code)]
    pub fn check_arena_cap(&self) -> MirrorCoreResult<()> {
        if self.max_arena_entries == 0 {
            return Ok(());
        }
        let current = self.total_arena_count();
        if current >= self.max_arena_entries {
            return Err(MirrorCoreError::BudgetExceeded {
                budget: "max_slots",
                limit: self.max_arena_entries,
            });
        }
        Ok(())
    }
}


pub type CoreError = MirrorCoreError;

pub type CoreResult<T> = MirrorCoreResult<T>;

pub type ValueStore = MirrorValueStore;


// `crates/vb_core/src/limits.rs:39`.
#[allow(non_upper_case_globals)]
pub const MAX_BLOB_BYTES_PER_VALUE: usize = 16_777_216;

// `crates/vb_core/src/limits.rs:33`.
#[allow(non_upper_case_globals)]
pub const MAX_LIST_ITEMS_PER_VALUE: usize = 65_535;

// `crates/vb_core/src/limits.rs:35`.
#[allow(non_upper_case_globals)]
pub const MAX_OBJECT_FIELDS_PER_VALUE: usize = 65_535;

// `crates/vb_core/src/limits.rs:37`.
#[allow(non_upper_case_globals)]
pub const MAX_SYMBOL_BYTES_PER_VALUE: usize = 4_096;

//   - MirrorValueStore::with_max_slots   (production crates/vb_core/src/value_store.rs:69-80)
//   - MirrorValueStore::max_arena_entries (production crates/vb_core/src/value_store.rs:113-115)
//   - MirrorValueStore::total_arena_count (production crates/vb_core/src/value_store.rs:103-110)
//   - MirrorValueStore::check_arena_cap   (production crates/vb_core/src/value_store.rs:118-129)
#[allow(dead_code)]
fn prod_methods_drift_check_mirror() -> MirrorCoreResult<()> {
    // (production crates/vb_core/src/value_store.rs:42-51).
    let store = MirrorValueStore {
        max_arena_entries: 0,
        total_arena_count_field: 0,
    };

    let _ = MirrorValueStore::with_max_slots(0);
    let _ = store.max_arena_entries();
    let _ = store.total_arena_count();
    store.check_arena_cap()
}
