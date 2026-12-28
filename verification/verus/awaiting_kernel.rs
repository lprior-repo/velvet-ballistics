#[path = "../../crates/vb_runtime/src/shard/awaiting_kernel.rs"]
mod awaiting_kernel;

use vstd::prelude::*;

verus! {

pub fn record_boundary(sequence: Option<u64>) -> (out: bool)
    ensures out == sequence.is_some(),
{
    awaiting_kernel::record_timer_ask_boundary(sequence)
}

} // verus!
