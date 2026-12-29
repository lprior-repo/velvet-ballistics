#[path = "../../crates/vb_runtime/src/manual_gate/recovery_authorization.rs"]
mod recovery_authorization;

use vb_core::manual_gate::{AuthorizationKind, GateDecision};
use vstd::prelude::*;

verus! {

pub fn recovered_decision_selects_authorization_kind(decision: GateDecision) -> (out: AuthorizationKind)
    ensures
        out == (match decision {
            GateDecision::Approve => AuthorizationKind::Approve,
            GateDecision::BreakGlass => AuthorizationKind::BreakGlass,
            GateDecision::Deny | GateDecision::RequestMoreEvidence | GateDecision::Delegate => {
                AuthorizationKind::RoleOnly
            }
        }),
{
    recovery_authorization::recovery_authorization_kind(decision)
}

} // verus!
