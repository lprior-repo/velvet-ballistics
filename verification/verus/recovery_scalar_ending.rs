#[path = "../../crates/vb_storage/src/recovery/complete_scalar/driver/scalar_ending.rs"]
mod scalar_ending;

use scalar_ending::Ending;
use vstd::prelude::*;

verus! {

// None is a missing budget origin, before the remaining receipt checks.
fn first_refusal(
    budgeted: bool, seen: bool, active: bool, pending: bool,
    scalar: bool, count: u16, finished: bool, terminal: bool,
) -> (result: Option<Ending>)
    ensures
        result == (if budgeted && !seen { None }
            else if active && !pending { Some(Ending::Incomplete) }
            else if scalar && count > 0 { Some(Ending::Parallel) }
            else if finished && !terminal { Some(Ending::NoTerminal) }
            else { Some(Ending::Valid) }),
        (result == Some(Ending::Valid)) == ((!budgeted || seen) && (!active || pending)
            && (!scalar || count == 0) && (!finished || terminal)),
{
    if scalar_ending::missing_origin(budgeted, seen) {
        return None;
    }
    Some(scalar_ending::decide(active, active && pending, scalar, count, finished, terminal))
}

} // verus!
