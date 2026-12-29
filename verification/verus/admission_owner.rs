#[path = "../../crates/vb_runtime/src/run_checkpoint/admission_owner.rs"]
mod admission_owner;

use admission_owner::Owner;
use vstd::prelude::*;

verus! {

/// Even identical artifact digests cannot move one admission to another run.
fn unique_run(admitted: u64, first: u64, second: u64) -> (both: bool)
    ensures both ==> first == second,
{
    matches!(admission_owner::bind(admitted, first, true), Owner::Bound)
        && matches!(admission_owner::bind(admitted, second, true), Owner::Bound)
}

}
