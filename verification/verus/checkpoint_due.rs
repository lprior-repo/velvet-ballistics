#[path = "../../crates/vb_runtime/src/shard/checkpoint_due.rs"]
mod checkpoint_due;
use vstd::prelude::*;

verus! {

pub fn checkpoint_due(rows: u64, last: u64, every: u64, paused: bool) -> (out: bool)
    ensures out == checkpoint_due::due(rows, last, every, paused),
{
    checkpoint_due::due(rows, last, every, paused)
}

} // verus!
