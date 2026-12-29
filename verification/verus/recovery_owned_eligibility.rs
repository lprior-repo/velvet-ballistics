#[path = "../../crates/vb_storage/src/recovery/replay/owned_for_each/owned_eligibility.rs"]
mod owned_eligibility;

use vstd::prelude::*;

verus! {
// Inductive step for the try_fold. None is an already rejected prefix.
// The original `seen || kind?` does not inspect kind after a control.
fn extend(prefix: Option<bool>, valid: bool, kind: Option<bool>) -> (after: Option<bool>)
    ensures
        after.is_none() == (prefix.is_none() || !valid || (prefix == Some(false) && kind.is_none())),
        (after == Some(true)) == (valid && (prefix == Some(true) || (prefix == Some(false) && kind == Some(true)))),
        (after == Some(false)) == (valid && prefix == Some(false) && kind == Some(false)),
{
    match prefix {
        None => None,
        Some(seen) => {
            let inspected = if valid && !seen { kind } else { None };
            owned_eligibility::advance(seen, valid, inspected)
        },
    }
}

spec fn handle(v: (bool, bool, bool, bool)) -> bool {
    v.0 || v.1 || v.2 || v.3
}

fn retained(inputs: &[(bool, bool, bool, bool)]) -> (needed: bool)
    ensures needed == (exists|i: int| 0 <= i < inputs@.len() && handle(#[trigger] inputs@[i])),
{
    let mut i = 0;
    while i < inputs.len()
        invariant
            i <= inputs.len(),
            forall|k: int| 0 <= k < i ==> !handle(#[trigger] inputs@[k]),
        decreases inputs.len() - i,
    {
        let v = inputs[i];
        if owned_eligibility::needs_store(v.0, v.1, v.2, v.3) {
            assert(handle(inputs@[i as int]));
            return true;
        }
        i += 1;
    }
    false
}

// Both routes are vetoed by an unsupported row or a missing required store.
fn replay(failed: bool, plan: Option<bool>, required: bool, unsupported: bool,
          missing: bool, roots: bool) -> (ok: bool)
    ensures ok == ((required || (failed && plan.is_some())) && !unsupported && (!missing || !roots)),
{
    let routed = failed && plan.is_some();
    let mandatory = !routed && required;
    owned_eligibility::selected(routed, mandatory) && !unsupported && !(missing && roots)
}
} // verus!
