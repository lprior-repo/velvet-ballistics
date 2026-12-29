#[path = "../../crates/vb_runtime/src/shard/has_live_suspension_kernel.rs"]
mod has_live_suspension_kernel;
#[path = "../../crates/vb_runtime/src/shard/validate_run_exists_kernel.rs"]
mod validate_run_exists_kernel;

use vstd::prelude::*;

verus! {
fn suspension_is_present(timer: bool, ask: bool) -> (out: bool)
    ensures out == (timer || ask),
{ has_live_suspension_kernel::has_live_suspension(timer, ask) }

fn membership_is_preserved(present: bool) -> (out: bool)
    ensures out == present,
{ validate_run_exists_kernel::validate_run_exists(present) }
}
