#[path = "../../crates/vb_core/src/manual_gate/authorization.rs"]
mod authorization;

use vstd::prelude::*;

verus! {

#[verifier::external_type_specification]
pub struct ExAuthorizationKind(pub authorization::AuthorizationKind);

#[verifier::external_type_specification]
pub struct ExAuthorizationRefusal(pub authorization::AuthorizationRefusal);

#[verifier::external_type_specification]
pub struct ExAuthorizationInput(pub authorization::AuthorizationInput);

pub fn approve_refused_on_self_separation(
    input: authorization::AuthorizationInput,
) -> (out: Result<(), authorization::AuthorizationRefusal>)
    requires
        input.kind == authorization::AuthorizationKind::Approve,
    ensures
        out is Ok ==> !((input.high_risk || input.separation_distinct) && input.requester_is_approver),
{
    authorization::authorize(input)
}

pub fn break_glass_refused_on_self_separation(
    input: authorization::AuthorizationInput,
) -> (out: Result<(), authorization::AuthorizationRefusal>)
    requires
        input.kind == authorization::AuthorizationKind::BreakGlass,
    ensures
        out is Ok ==> !((input.high_risk || input.separation_distinct) && input.requester_is_approver),
{
    authorization::authorize(input)
}

}
