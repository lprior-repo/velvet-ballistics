#[path = "../../crates/vb_runtime/src/shard/lifecycle/gate_preflight.rs"]
mod gate_preflight;

use gate_preflight::Decision;
use vstd::prelude::*;

verus! {
fn admit(capacity: usize, legacy: usize, bound: usize, staged: usize,
         registered: bool, repeated: bool) -> (out: Decision)
    ensures
        (out == Decision::Accept) == (!registered && !repeated &&
            legacy as int + bound as int + staged as int + 1 <= capacity as int),
        registered || repeated ==> out == Decision::Conflict,
{
    let slots = gate_preflight::remaining(capacity, legacy, bound);
    gate_preflight::decide(registered, repeated, staged, slots)
}
}
