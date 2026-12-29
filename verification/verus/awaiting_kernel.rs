#[path = "../../crates/vb_runtime/src/shard/awaiting_kernel.rs"]
mod awaiting_kernel;

use vstd::prelude::*;

verus! {

fn unfenced_accepts() -> (out: bool)
    ensures out,
{
    awaiting_kernel::require_unfenced(false)
}

fn fenced_rejects() -> (out: bool)
    ensures !out,
{
    awaiting_kernel::require_unfenced(true)
}

fn prepare_schedule_decision(register_timer: bool, ask: bool) -> (out: awaiting_kernel::AwaitingScheduleDecision)
    ensures
        out.deadline == register_timer,
        out.boundary == ask,
        out.timer == register_timer,
{
    awaiting_kernel::prepare_awaiting_schedule(register_timer, ask)
}

fn record_boundary(sequence: Option<u64>) -> (out: bool)
    ensures out == sequence.is_some(),
{
    awaiting_kernel::record_timer_ask_boundary(sequence)
}

} // verus!
