// Resolve the runtime's vb_core::manual_gate import to the actual production files.
extern crate self as vb_core;
#[path = "../../crates/vb_core/src/manual_gate/authorization.rs"]
mod authorization;
#[path = "../../crates/vb_core/src/manual_gate/gate_decision.rs"]
mod gate_decision;
pub mod manual_gate {
    pub use crate::authorization::{AuthorizationInput, AuthorizationKind, AuthorizationRefusal, authorize};
    pub use crate::gate_decision::GateDecision;
}

#[path = "../../crates/vb_runtime/src/manual_gate/recovery_authorization.rs"]
mod recovery_authorization;

use manual_gate::{AuthorizationInput, AuthorizationKind, GateDecision};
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

/// The caller's provisional kind cannot downgrade either approving decision.
fn authorize_recovered_decision(decision: GateDecision, input: AuthorizationInput)
    requires
        decision == GateDecision::Approve || decision == GateDecision::BreakGlass,
        input.requester_is_approver && (input.high_risk || input.separation_distinct),
{
    let result = recovery_authorization::authorize_recovered(decision, input);
    assert(result.is_err());
}

} // verus!
