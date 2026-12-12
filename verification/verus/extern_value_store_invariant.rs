#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

verus! {

#[path = "production_inner/value_store_invariant_production.rs"]
pub mod prod_src;

#[verifier::external]
fn prod_methods_drift_check() {
    let _stub = prod_src::ValueStoreStub { max_arena_entries: 0, total_arena_count_field: 0 };

    let _ = _stub.check_arena_cap_stub();
}

}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObjectField {
    pub key: MirrorSymbolId,
    pub value: MirrorSlotValue,
    pub taint: MirrorTaint,
}

impl ObjectField {
    pub const fn clean(key: MirrorSymbolId, value: MirrorSlotValue) -> Self {
        Self {
            key,
            value,
            taint: MirrorTaint::Clean,
        }
    }

    pub const fn with_taint(
        key: MirrorSymbolId,
        value: MirrorSlotValue,
        taint: MirrorTaint,
    ) -> Self {
        Self { key, value, taint }
    }
}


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


#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MirrorCoreError {
    BudgetExceeded { budget: &'static str, limit: u64 },
}

pub type MirrorCoreResult<T> = Result<T, MirrorCoreError>;


#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MirrorValueStore {
    pub max_arena_entries: u64,
    pub total_arena_count_field: u64,
}

impl MirrorValueStore {
    #[allow(dead_code)]
    pub fn with_max_slots(max_slots: u16) -> Self {
        Self {
            max_arena_entries: u64::from(max_slots),
            total_arena_count_field: 0,
        }
    }

    #[allow(dead_code)]
    pub const fn max_arena_entries(&self) -> u64 {
        self.max_arena_entries
    }

    #[allow(dead_code)]
    pub fn total_arena_count(&self) -> u64 {
        self.total_arena_count_field
    }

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


#[allow(non_upper_case_globals)]
pub const MAX_BLOB_BYTES_PER_VALUE: usize = 16_777_216;

#[allow(non_upper_case_globals)]
pub const MAX_LIST_ITEMS_PER_VALUE: usize = 65_535;

#[allow(non_upper_case_globals)]
pub const MAX_OBJECT_FIELDS_PER_VALUE: usize = 65_535;

#[allow(non_upper_case_globals)]
pub const MAX_SYMBOL_BYTES_PER_VALUE: usize = 4_096;

#[allow(dead_code)]
fn prod_methods_drift_check_mirror() -> MirrorCoreResult<()> {
    let store = MirrorValueStore {
        max_arena_entries: 0,
        total_arena_count_field: 0,
    };

    let _ = MirrorValueStore::with_max_slots(0);
    let _ = store.max_arena_entries();
    let _ = store.total_arena_count();
    store.check_arena_cap()
}
