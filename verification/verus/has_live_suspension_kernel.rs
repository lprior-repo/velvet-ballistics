#[path = "../../crates/vb_runtime/src/shard/has_live_suspension_kernel.rs"]
mod has_live_suspension_kernel;

use vstd::prelude::*;

verus! {
fn suspension_is_present(timer: bool, ask: bool) -> (out: bool)
    ensures out == (timer || ask),
{ has_live_suspension_kernel::has_live_suspension(timer, ask) }
}

