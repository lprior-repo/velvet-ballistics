#[path = "../../crates/vb_runtime/src/shard/awaiting_kernel.rs"]
mod awaiting_kernel;

use vstd::prelude::*;

verus! {

pub fn unfenced_accepts(fenced: bool) -> (out: bool)
    ensures out == !fenced,
{
    awaiting_kernel::require_unfenced(fenced)
}

} // verus!
