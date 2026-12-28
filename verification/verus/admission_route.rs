#[path = "../../crates/vb_runtime/src/admission/admission_route.rs"]
mod admission_route;

use vstd::prelude::*;

verus! {

pub fn budget_then_artifact(durable: bool, relaxed: bool, found: bool, verified: bool) -> (ok: bool)
    ensures ok && durable ==> found && verified,
        ok ==> durable || relaxed,
        !durable && relaxed ==> ok,
{
    let budget = admission_route::required(durable, relaxed);
    if budget.is_none() || (durable && !found) { return false; }
    match admission_route::required(durable, relaxed) {
        Some(true) => verified,
        Some(false) => true,
        None => false,
    }
}

} // verus!
