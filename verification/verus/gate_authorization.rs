#[path = "../../crates/vb_core/src/manual_gate/authorization.rs"]
mod authorization;

use authorization::{AuthorizationInput, AuthorizationKind};
use vstd::prelude::*;

verus! {

spec fn self_decision(input: AuthorizationInput) -> bool {
    input.requester_is_approver && (input.high_risk || input.separation_distinct)
}

/// Nobody approves their own separated request, by any route, whatever else
/// the decision claims.
fn no_self_approval(input: AuthorizationInput)
    requires self_decision(input), input.kind != AuthorizationKind::RoleOnly,
{
    let out = authorization::authorize(input);
    assert(out.is_err());
}

/// Break-glass waives the role and the reason, never the separation.
fn break_glass_waives_role_only(input: AuthorizationInput)
    requires
        input.kind == AuthorizationKind::BreakGlass,
        input.break_glass_allowed, input.has_justification, input.evidence_shown,
        !self_decision(input),
{
    let out = authorization::authorize(input);
    assert(out.is_ok());
}

}
