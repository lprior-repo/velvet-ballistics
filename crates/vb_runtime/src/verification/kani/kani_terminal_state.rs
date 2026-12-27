#![cfg(kani)]
#![forbid(unsafe_code)]

use kani_support::fixed_random_state;
use std::mem::ManuallyDrop;

use indexmap::IndexMap;
use vb_core::action::ActionTicket;
use vb_core::ids::{ActionId, RunId, SeqNo, StepIdx};

use crate::shard::types::{RunAggregate, RunState, RuntimeState};

fn any_runtime_state() -> RuntimeState {
    match kani::any::<u8>() % 5 {
        0 => RuntimeState::Initial,
        1 => RuntimeState::Running,
        2 => RuntimeState::Resumable,
        3 => RuntimeState::Resuming,
        _ => RuntimeState::Failed,
    }
}

fn any_action_ticket(run: RunId) -> ActionTicket {
    ActionTicket {
        run,
        step: StepIdx::new(kani::any::<u16>()),
        seq: SeqNo::new(kani::any::<u64>()),
        action: ActionId::new(kani::any::<u16>()),
        run_attempt: kani::any::<u16>(),
        attempt: kani::any::<u16>(),
        idempotency_key: kani::any::<u128>(),
        capacity: kani::any::<u16>(),
        fencing_token: kani::any::<u64>(),
    }
}

const TERMINAL_CAPACITY: usize = 4;

fn terminal_aggregate() -> (RunId, ManuallyDrop<RunAggregate>) {
    let raw: u64 = kani::any();
    let run = RunId::new(raw);
    let runs = ManuallyDrop::new(IndexMap::<RunId, RunState>::new());
    let mut aggregate = ManuallyDrop::new(RunAggregate::new());
    assert!(ManuallyDrop::new(aggregate.checked_out_insert(run, TERMINAL_CAPACITY)).is_ok());
    assert!(ManuallyDrop::new(aggregate.terminal_insert(&runs, run, TERMINAL_CAPACITY)).is_ok(),);
    (run, aggregate)
}

// Kani #5101 affects aggregate indexes. Fixed keys prove no iteration order.
#[kani::proof]
#[kani::stub(std::hash::RandomState::new, fixed_random_state)]
// Each index has at most one key. Kani models hashbrown’s SIMD
// control group with a loop over 16 lanes plus an exit check.
// Retain the indexes and results to exclude recursive state and error drops.
#[kani::unwind(17)]
fn kani_terminal_state_rejects_runtime_state() {
    let (run, mut aggregate) = terminal_aggregate();
    let runs = ManuallyDrop::new(IndexMap::<RunId, RunState>::new());
    kani::assert(
        aggregate.terminal_contains(run),
        "run is retained as terminal",
    );
    kani::assert(
        aggregate.runtime_state_get(run).is_none(),
        "terminal run has no runtime state",
    );
    kani::assert(
        !aggregate.run_is_live_for_boundary(&runs, run),
        "terminal run is not live for boundaries",
    );
    kani::assert(
        matches!(
            &*ManuallyDrop::new(aggregate.terminal_insert(&runs, run, TERMINAL_CAPACITY)),
            Ok(false)
        ),
        "re-marking a terminal run is a no-op",
    );
    let state = any_runtime_state();
    kani::assert(
        ManuallyDrop::new(aggregate.runtime_state_insert(&runs, run, state, TERMINAL_CAPACITY))
            .is_err(),
        "terminal run rejects runtime-state insert",
    );
    kani::assert(
        aggregate.terminal_contains(run),
        "run stays terminal after rejected insert",
    );
    kani::assert(
        aggregate.runtime_state_get(run).is_none(),
        "rejected insert leaves no runtime state",
    );
}

// Kani #5101 affects aggregate indexes. Fixed keys prove no iteration order.
#[kani::proof]
#[kani::stub(std::hash::RandomState::new, fixed_random_state)]
// Each index has at most one key. Kani models hashbrown’s SIMD
// control group with a loop over 16 lanes plus an exit check.
// Retain the indexes and results to exclude recursive state and error drops.
#[kani::unwind(17)]
fn kani_terminal_state_rejects_pending() {
    let (run, mut aggregate) = terminal_aggregate();
    let runs = ManuallyDrop::new(IndexMap::<RunId, RunState>::new());
    // Both timer and action insertion reject a failed liveness guard before
    // reading a deadline. Check that guard without asking the host for time.
    assert!(!aggregate.run_is_live_for_boundary(&runs, run));
    kani::assert(
        ManuallyDrop::new(aggregate.pending_action_insert(
            &runs,
            TERMINAL_CAPACITY,
            run,
            any_action_ticket(run),
        ))
        .is_err(),
        "terminal run rejects pending actions",
    );
    kani::assert(
        aggregate.pending_timer_len() == 0,
        "no pending timer recorded for terminal run",
    );
    kani::assert(
        aggregate.pending_action_len() == 0,
        "no pending action recorded for terminal run",
    );
}
