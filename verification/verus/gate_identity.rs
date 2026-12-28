#[path = "../../crates/vb_core/src/manual_gate/gate_identity.rs"]
mod gate_identity;

use vstd::prelude::*;

verus! {

pub fn bound_request(blank: bool, bytes: usize, cap: usize, action: bool,
    artifact_zero: bool, policy_zero: bool, input_zero: bool, attempt: bool) -> (ok: bool)
    ensures ok ==> !blank && bytes <= cap && action && attempt,
        ok ==> !artifact_zero && !policy_zero && !input_zero,
{
    let role = gate_identity::text(blank, bytes, cap);
    gate_identity::identified(true, true, action, role)
        && gate_identity::binding(artifact_zero, policy_zero, input_zero, attempt)
}

pub fn raise_risk(reversible: bool) -> (out: (bool, bool))
    ensures !out.0, out.1 == !reversible,
{
    (gate_identity::display(false, reversible), gate_identity::display(true, reversible))
}

} // verus!
