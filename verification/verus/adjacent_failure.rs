#[path = "../../crates/vb_runtime/src/runtime/retry_recovery/validation/adjacent_failure.rs"]
mod adjacent_failure;

use adjacent_failure::Failure;
use vstd::prelude::*;

verus! {

/// An adjacent failure can justify only one run/step/action/attempt identity.
fn unique_failure(row: Option<Failure>, a: Failure, b: Failure) -> (both: bool)
    ensures both ==> a == b && row.is_some(),
{
    adjacent_failure::exact(row, a) && adjacent_failure::exact(row, b)
}

}
