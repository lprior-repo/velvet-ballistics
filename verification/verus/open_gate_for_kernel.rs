#[path = "../../crates/vb_runtime/src/shard/open_gate_for_kernel.rs"]
mod open_gate_for_kernel;

use vstd::prelude::*;

verus! {
fn legacy_gate_wins(legacy: Option<u64>, bound: Option<u64>) -> (out: Option<u64>)
    ensures out == (if legacy.is_some() { legacy } else { bound }),
{ open_gate_for_kernel::open_gate_for(legacy, bound) }
}

