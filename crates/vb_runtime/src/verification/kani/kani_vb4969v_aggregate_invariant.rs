#![forbid(unsafe_code)]
#![cfg(kani)]

use indexmap::IndexMap;
use kani_support::fixed_random_state;
use std::mem::ManuallyDrop;
use vb_core::ids::RunId;

use crate::shard::types::{RunAggregate, RunState, RuntimeState};

const ACTIVE_CAPACITY: usize = 1;
const LIVE_STATE_DOMAIN: u8 = 4;

fn symbolic_live_runtime_state() -> RuntimeState {
    let variant = kani::any::<u8>() % LIVE_STATE_DOMAIN;
    kani::cover!(variant == 0, "aggregate invariant Initial state covered");
    kani::cover!(variant == 1, "aggregate invariant Running state covered");
    kani::cover!(variant == 2, "aggregate invariant Resumable state covered");
    kani::cover!(variant == 3, "aggregate invariant Resuming state covered");
    match variant {
        0 => RuntimeState::Initial,
        1 => RuntimeState::Running,
        2 => RuntimeState::Resumable,
        _ => RuntimeState::Resuming,
    }
}

// Kani #5101 affects the aggregate indexes. Fixed keys prove no iteration order.
#[kani::proof]
#[kani::stub(std::hash::RandomState::new, fixed_random_state)]
// Each index has at most one key. Kani models hashbrown’s SIMD
// control group with a loop over 16 lanes plus an exit check.
// Retain the indexes and results to exclude recursive state and error drops.
#[kani::unwind(17)]
fn kani_vb4969v_terminal_membership_excludes_runtime_state_minimal() {
    let run = RunId::new(kani::any());
    let live_state = symbolic_live_runtime_state();
    let post_terminal_state = symbolic_live_runtime_state();
    let mut aggregate = ManuallyDrop::new(RunAggregate::new());
    let runs = ManuallyDrop::new(IndexMap::<RunId, RunState>::new());
    assert!(ManuallyDrop::new(aggregate.checked_out_insert(run, ACTIVE_CAPACITY)).is_ok());
    assert!(
        ManuallyDrop::new(aggregate.runtime_state_insert(&runs, run, live_state, ACTIVE_CAPACITY))
            .is_ok()
    );
    assert_eq!(aggregate.runtime_state_get(run), Some(live_state));
    assert!(matches!(
        &*ManuallyDrop::new(aggregate.terminal_insert(&runs, run, ACTIVE_CAPACITY)),
        Ok(true)
    ));
    assert!(aggregate.terminal_contains(run));
    assert!(!aggregate.checked_out_contains(run));
    assert!(aggregate.runtime_state_get(run).is_none());
    assert!(matches!(
        &*ManuallyDrop::new(aggregate.runtime_state_insert(
            &runs,
            run,
            post_terminal_state,
            ACTIVE_CAPACITY
        )),
        Err(crate::RuntimeError::RunAlreadyExists)
    ));
    assert!(aggregate.runtime_state_get(run).is_none());
}
