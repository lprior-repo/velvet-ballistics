#![forbid(unsafe_code)]
#![cfg(kani)]

use crate::error::RuntimeError;
use crate::runtime::Runtime;
use std::mem::ManuallyDrop;
use vb_core::ids::RunId;

// answer_ask, list_events, capture_timer_entry, timer_entry_fired and
// take_inspect_response share this lookup. Their public error propagation is
// checked in runtime_tests/{gate_decisions_and_migration,migrated_run_methods}.
// Four occupancy bits cover absent, migrated and competing owners. The scan
// visits at most four shards and then checks its exit condition.
#[kani::proof]
#[kani::unwind(5)]
fn kani_sxkz6_answer_ask_unknown_run_returns_not_found() {
    let owners: [bool; 4] = kani::any();
    let home = usize::from(kani::any::<u8>() % 4);
    let result = ManuallyDrop::new(Runtime::owner_index(&owners, home, |present| *present));
    if owners[home] {
        assert!(matches!(&*result, Ok(index) if *index == home));
    } else if owners[0] {
        assert!(matches!(&*result, Ok(0)));
    } else if owners[1] {
        assert!(matches!(&*result, Ok(1)));
    } else if owners[2] {
        assert!(matches!(&*result, Ok(2)));
    } else if owners[3] {
        assert!(matches!(&*result, Ok(3)));
    } else {
        assert!(matches!(&*result, Err(RuntimeError::RunNotFound)));
    }
}

// Directly check the production hash decision without constructing queues.
#[kani::proof]
fn kani_sxkz6_shard_index_bounded() {
    let count = usize::from(kani::any::<u8>() % 4) + 1;
    let run = RunId::new(kani::any());
    let index = Runtime::home_index(run, count);
    assert!(index < count);
    assert_eq!(index as u64, run.get() % count as u64);
}

// Runs separated by a complete shard cycle must have the same home.
#[kani::proof]
fn kani_sxkz6_shard_index_determinism() {
    let count = kani::any::<u8>() % 4 + 1;
    let id = u64::from(kani::any::<u32>());
    let next = id + u64::from(count);
    assert_eq!(
        Runtime::home_index(RunId::new(id), usize::from(count)),
        Runtime::home_index(RunId::new(next), usize::from(count))
    );
}
