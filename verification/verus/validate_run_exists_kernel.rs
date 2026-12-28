#[path = "../../crates/vb_runtime/src/shard/validate_run_exists_kernel.rs"]
mod validate_run_exists_kernel;

use vstd::prelude::*;

verus! {
fn membership_is_preserved(present: bool) -> (out: bool)
    ensures out == present,
{ validate_run_exists_kernel::validate_run_exists(present) }
}

