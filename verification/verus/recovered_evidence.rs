#[path = "../../crates/vb_runtime/src/recovery/full/admission/evidence.rs"]
mod evidence;

use vstd::prelude::*;

verus! {

fn admissible(budget: bool, input: bool, pin: Option<bool>, digest: Option<bool>) -> (ok: bool)
    ensures ok == (budget && input && pin == Some(true) && digest == Some(true)),
{
    evidence::current(budget, input, pin.is_some()).is_ok()
        && evidence::policy(digest).is_ok()
        && evidence::policy(pin).is_ok()
}

} // verus!
