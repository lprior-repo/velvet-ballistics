#![forbid(unsafe_code)]

//! TigerBeetle VOPR-style deterministic runtime simulator for Velvet Ballistics.
//!
//! Exercises three core runtime safety invariants across 512 deterministic
//! `StdRng::seed_from_u64(seed)` seeds per suite (1,536 seeded simulation runs):
//!
//! 1. Fencing token / epoch / attempt monotonicity and stale rejection:
//!    Randomized concurrent runs with immediate-retry `Do` steps verify that
//!    shard-minted fencing tokens strictly increase across issuances, stale or
//!    forged non-zero fencing tokens are rejected with `StaleFencingToken`
//!    without mutating journal or pending ticket state, stale attempts and
//!    forged `run_attempt` tickets are rejected, and authentic current tickets
//!    (plus recovery-compatible zero-token tickets) are accepted.
//! 2. Cancel / kill lattice monotonicity and idempotence:
//!    Randomized interleaved `cancel_run`, `kill_run`, action completions,
//!    action failures, and ticks verify that terminal states (`Completed`,
//!    `Cancelled`, `Killed`) never regress, a killed run is never downgraded to
//!    cancelled or active, duplicate terminal commands append zero extra journal
//!    events and leave counters invariant, and `RunFrame` `StepState`
//!    transitions match `is_valid_step_state_transition` with absorbing
//!    terminal states.
//! 3. `SlotCell` & `join_taint` monotonicity:
//!    Randomized `SlotCell`, `RunFrame`, `join_taint`, `propagate_action_taint`,
//!    `resolved_node_output_taint`, and end-to-end runtime `ActionOutputReady`
//!    sequences verify semilattice laws, uninitialized-slot taint rejection,
//!    and strict taint monotonicity (once tainted above `Taint::Clean`, never
//!    silently downgraded back to `Taint::Clean`).

mod common;
mod fencing;
mod lattice;
mod slot_taint;
