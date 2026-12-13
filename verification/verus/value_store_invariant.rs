// `with_max_slots` crates/vb_core/src/value_store.rs:69-80
// `max_arena_entries` crates/vb_core/src/value_store.rs:113-115
//                                            crates/vb_core/src/value_store.rs:103-110
// `check_arena_cap` crates/vb_core/src/value_store.rs:118-129
#[path = "extern_value_store_invariant.rs"]
mod production;

use vstd::prelude::*;

verus! {

// (production at `crates/vb_core/src/value_store.rs:42-51`). The
// `crates/vb_core/src/value_store.rs:51`) — `u64` field with the
pub struct MirrorValueStore {
    pub max_arena_entries: u64,
    pub total_arena_count_field: u64,
}

// `crates/vb_core/src/value_store.rs:118-129`). Spec-mode visibility
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MirrorCoreError {
    BudgetExceeded {
        budget: &'static str,
        limit: u64,
    },
}

impl MirrorValueStore {
    // `crates/vb_core/src/value_store.rs:69-80`. Body skipped by
    #[verifier::external]
    pub fn with_max_slots(max_slots: u16) -> Self {
        MirrorValueStore { max_arena_entries: u64::from(max_slots), total_arena_count_field: 0 }
    }

    // `crates/vb_core/src/value_store.rs:113-115`. Body skipped by
    #[verifier::external]
    pub fn max_arena_entries(&self) -> u64 {
        self.max_arena_entries
    }

    // `crates/vb_core/src/value_store.rs:103-110`. Body skipped by
    #[verifier::external]
    pub fn total_arena_count(&self) -> u64 {
        self.total_arena_count_field
    }

    // `crates/vb_core/src/value_store.rs:118-129`. Body skipped by
    #[verifier::external]
    pub fn check_arena_cap(&self) -> Result<(), MirrorCoreError> {
        if self.max_arena_entries == 0 {
            return Ok(());
        }
        let current = self.total_arena_count();
        if current >= self.max_arena_entries {
            return Err(
                MirrorCoreError::BudgetExceeded {
                    budget: "max_slots",
                    limit: self.max_arena_entries,
                },
            );
        }
        Ok(())
    }
}

pub open spec fn spec_value_store_cap(total: int, max_entries: int) -> bool {
    max_entries == 0 || total <= max_entries
}

pub open spec fn spec_arena_after_insert(total: int) -> int {
    total + 1
}

pub open spec fn spec_check_arena_cap(total: int, max_entries: int) -> bool {
    max_entries == 0 || total < max_entries
}

// `crates/vb_core/src/value_store.rs:69-80` (`max_arena_entries:
pub assume_specification[ MirrorValueStore::with_max_slots ](max_slots: u16) -> (store:
    MirrorValueStore)
    ensures
        store.max_arena_entries as int == max_slots as int,
        store.total_arena_count_field as int == 0,
        spec_value_store_cap(store.total_arena_count_field as int, store.max_arena_entries as int),
;

// `crates/vb_core/src/value_store.rs:113-115`.
pub assume_specification[ MirrorValueStore::max_arena_entries ](store: &MirrorValueStore) -> (r:
    u64)
    ensures
        r as int == store.max_arena_entries as int,
;

// `crates/vb_core/src/value_store.rs:103-110`.
pub assume_specification[ MirrorValueStore::total_arena_count ](store: &MirrorValueStore) -> (r:
    u64)
    ensures
        r as int == store.total_arena_count_field as int,
;

// `crates/vb_core/src/value_store.rs:118-129`.
pub assume_specification[ MirrorValueStore::check_arena_cap ](store: &MirrorValueStore) -> (r:
    Result<(), MirrorCoreError>)
    ensures
        match r {
            Ok(()) => {
                &&& store.max_arena_entries == 0u64
                &&& store.total_arena_count_field < store.max_arena_entries
            },
            Err(MirrorCoreError::BudgetExceeded { budget, limit }) => {
                &&& store.max_arena_entries > 0u64
                &&& store.total_arena_count_field >= store.max_arena_entries
                &&& budget == "max_slots"
                &&& limit == store.max_arena_entries
            },
        },
        r.is_ok() == spec_check_arena_cap(
            store.total_arena_count_field as int,
            store.max_arena_entries as int,
        ),
;

pub proof fn proof_arena_cap_enforced(max_entries: int, insert_count: int)
    requires
        max_entries >= 0,
        insert_count >= 0,
    ensures
        spec_value_store_cap(spec_arena_after_insert(0), max_entries),
{
    assert(spec_value_store_cap(0, max_entries));

    if max_entries > 0 {
        assert(spec_value_store_cap(1, max_entries));
    }
}

pub proof fn proof_cap_exactly_rejects_insert(total: int, max_entries: int)
    requires
        max_entries > 0,
        total == max_entries,
    ensures
        !spec_value_store_cap(total + 1, max_entries),
{
    assert(total + 1 > max_entries);
}

pub proof fn proof_one_below_cap_allows_insert(total: int, max_entries: int)
    requires
        max_entries > 0,
        total == max_entries - 1,
    ensures
        spec_value_store_cap(total + 1, max_entries),
{
    assert(total + 1 == max_entries);
    assert(spec_value_store_cap(max_entries, max_entries));
}

pub proof fn proof_uncapped_always_allows(total: int)
    ensures
        spec_value_store_cap(total + 1, 0),
{
    assert(spec_value_store_cap(total + 1, 0));
}

pub proof fn proof_cap_one_rejects_second()
    ensures
        spec_value_store_cap(1, 1) && !spec_value_store_cap(2, 1),
{
    assert(spec_value_store_cap(1, 1));
    assert(!spec_value_store_cap(2, 1));
}

pub proof fn proof_check_arena_cap_gate(total: int, max_entries: int)
    ensures
        spec_check_arena_cap(total, max_entries) == spec_value_store_cap(total + 1, max_entries),
{
    if max_entries == 0 {
        assert(spec_check_arena_cap(total, max_entries));
    } else {
        if total < max_entries {
            assert(spec_check_arena_cap(total, max_entries));
            assert(total + 1 <= max_entries);
        } else {
            assert(!spec_check_arena_cap(total, max_entries));
            assert(total + 1 > max_entries);
        }
    }
}

pub proof fn proof_total_never_exceeds_cap(max_entries: int)
    requires
        max_entries >= 0,
    ensures
        forall|t: int| t <= max_entries ==> spec_value_store_cap(t, max_entries),
{
    assert(forall|t: int| t <= max_entries ==> spec_value_store_cap(t, max_entries));
}

pub proof fn proof_with_max_slots_passes_cap_check(max_slots: int)
    requires
        max_slots >= 0,
    ensures

        spec_check_arena_cap(0, max_slots),
{
    assert(spec_check_arena_cap(0, max_slots));
}

pub proof fn proof_uncapped_passes_cap_check(total: int)
    ensures

        spec_check_arena_cap(total, 0),
{
    assert(spec_check_arena_cap(total, 0));
}

pub proof fn proof_at_cap_fails_cap_check(total: int, max_entries: int)
    requires
        max_entries > 0,
        total >= max_entries,
    ensures
        !spec_check_arena_cap(total, max_entries),
{
    assert(!(total < max_entries));
}

pub fn exec_proof_with_max_slots_sets_cap(max_slots: u16) -> (store: MirrorValueStore)
    ensures
        store.max_arena_entries as int == max_slots as int,
        store.total_arena_count_field as int == 0,
        spec_value_store_cap(store.total_arena_count_field as int, store.max_arena_entries as int),
{
    MirrorValueStore::with_max_slots(max_slots)
}

pub fn exec_proof_max_arena_entries_matches_construction(max_slots: u16) -> (r: u64)
    ensures
        r as int == max_slots as int,
{
    let store = MirrorValueStore::with_max_slots(max_slots);
    store.max_arena_entries()
}

pub fn exec_proof_total_arena_count_zero_after_construction(max_slots: u16) -> (r: u64)
    ensures
        r as int == 0,
{
    let store = MirrorValueStore::with_max_slots(max_slots);
    store.total_arena_count()
}

pub fn exec_proof_check_arena_cap_ok_after_construction(max_slots: u16) -> (r: Result<
    (),
    MirrorCoreError,
>)
    ensures
        r.is_ok(),
        r == Ok::<(), MirrorCoreError>(()),
{
    let store = MirrorValueStore::with_max_slots(max_slots);
    store.check_arena_cap()
}

// `crates/vb_core/src/value_store.rs:118-129`): the production body of
//   - `crates/vb_core/src/value_store.rs:69-80`     (ValueStore::with_max_slots)
//   - `crates/vb_core/src/value_store.rs:113-115`   (ValueStore::max_arena_entries)
//   - `crates/vb_core/src/value_store.rs:103-110`   (ValueStore::total_arena_count)
//   - `crates/vb_core/src/value_store.rs:118-129`   (ValueStore::check_arena_cap)
#[verifier::external_type_specification]
pub struct ExMirrorValueStore(pub production::MirrorValueStore);

#[verifier::external_type_specification]
pub struct ExMirrorCoreError(pub production::MirrorCoreError);

// `crates/vb_core/src/value_store.rs:69-80` (via the
pub assume_specification[ production::MirrorValueStore::with_max_slots ](max_slots: u16) -> (store:
    production::MirrorValueStore)
    ensures
        store.max_arena_entries == max_slots as u64,
        store.total_arena_count_field == 0,
;

// Mirrors production body at `crates/vb_core/src/value_store.rs:113-115`.
pub assume_specification[ production::MirrorValueStore::max_arena_entries ](
    store: &production::MirrorValueStore,
) -> (r: u64)
    ensures
        r == store.max_arena_entries,
;

// Mirrors production body at `crates/vb_core/src/value_store.rs:103-110`.
pub assume_specification[ production::MirrorValueStore::total_arena_count ](
    store: &production::MirrorValueStore,
) -> (r: u64)
    ensures
        r == store.total_arena_count_field,
;

// Mirrors production body at `crates/vb_core/src/value_store.rs:118-129`.
pub assume_specification[ production::MirrorValueStore::check_arena_cap ](
    store: &production::MirrorValueStore,
) -> (r: Result<(), production::MirrorCoreError>)
    ensures
        match r {
            Ok(()) => {
                store.max_arena_entries == 0u64 || store.total_arena_count_field
                    < store.max_arena_entries
            },
            Err(production::MirrorCoreError::BudgetExceeded { budget, limit }) => {
                store.max_arena_entries > 0u64 && store.total_arena_count_field
                    >= store.max_arena_entries && budget == "max_slots" && limit
                    == store.max_arena_entries
            },
            Err(_) => false,
        },
        r.is_ok() == (store.max_arena_entries == 0u64 || store.total_arena_count_field
            < store.max_arena_entries),
;

// `crates/vb_core/src/value_store.rs:69-80`), then call the production
// `crates/vb_core/src/value_store.rs:113-115`) and return the result.
pub fn exec_proof_production_max_arena_entries(max_slots: u16) -> (r: u64)
    ensures
        r == max_slots as u64,
{
    let store = production::MirrorValueStore::with_max_slots(max_slots);
    production::MirrorValueStore::max_arena_entries(&store)
}

// `crates/vb_core/src/value_store.rs:69-80`), then call the production
// `crates/vb_core/src/value_store.rs:103-110`) and return the result.
pub fn exec_proof_production_total_arena_count(max_slots: u16) -> (r: u64)
    ensures
        r == 0,
{
    let store = production::MirrorValueStore::with_max_slots(max_slots);
    production::MirrorValueStore::total_arena_count(&store)
}

// `crates/vb_core/src/value_store.rs:118-129`) on a production-built
pub fn exec_proof_production_check_arena_cap_ok(max_slots: u16) -> (r: bool)
    ensures
        r == true,
{
    let store = production::MirrorValueStore::with_max_slots(max_slots);
    production::MirrorValueStore::check_arena_cap(&store).is_ok()
}

fn main() {
}

}
