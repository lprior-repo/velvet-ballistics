#[path = "../../crates/vb_runtime/src/runtime/recovery_seed/owned/recovery_owned_candidate.rs"]
mod recovery_owned_candidate;
use vstd::prelude::*;

verus! {
// For any already scanned prefix, adding one node preserves earlier routes.
fn extend(controls: bool, inputs: bool, seen: bool, action: bool, delay: Option<u64>) -> (ok: bool)
    ensures
        ok == (controls || inputs || seen || (action && delay == Some(0u64))),
        !controls && !inputs && !seen && delay != Some(0u64) ==> !ok,
{
    let inputs_checked = !controls && inputs;
    let retry = !controls && !inputs_checked && (seen || recovery_owned_candidate::immediate(action, delay));
    recovery_owned_candidate::eligible(controls, inputs_checked, retry)
}
} // verus!
