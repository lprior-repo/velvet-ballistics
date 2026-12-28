#[path = "../../crates/vb_runtime/src/manual_gate/gate_replay.rs"]
mod gate_replay;

use vstd::prelude::*;

verus! {

pub fn delegate_then_approve(same_target: bool, same_requester: bool, required: bool,
    delegate_matches: bool, same_sequence: bool) -> (closed: bool)
    ensures closed == (!same_target && same_sequence && delegate_matches && (!required || !same_requester)),
{
    let pending = gate_replay::distinct(same_target) && !gate_replay::terminal(false, false, false);
    pending && gate_replay::opening(true, true, same_sequence)
        && gate_replay::separated(true, required, same_requester)
        && gate_replay::delegated(false, delegate_matches)
        && gate_replay::terminal(true, false, false)
}

pub fn timeout_after_delegation() -> (closed: bool)
    ensures closed,
{
    gate_replay::delegated(true, false) && gate_replay::terminal(false, false, true)
}

} // verus!
