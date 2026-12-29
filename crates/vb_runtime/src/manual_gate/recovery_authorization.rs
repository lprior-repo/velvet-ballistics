#![forbid(unsafe_code)]

use vb_core::manual_gate::{
    AuthorizationInput, AuthorizationKind, AuthorizationRefusal, GateDecision, authorize,
};

/// Re-authorize a legacy decision reconstructed during recovery.
///
/// Non-approving decisions still require the role-only check. Approval and
/// break-glass decisions use the same authorization rule as live evaluation.
#[must_use]
pub(crate) const fn recovery_authorization_kind(decision: GateDecision) -> AuthorizationKind {
    match decision {
        GateDecision::Approve => AuthorizationKind::Approve,
        GateDecision::BreakGlass => AuthorizationKind::BreakGlass,
        GateDecision::Deny | GateDecision::RequestMoreEvidence | GateDecision::Delegate => {
            AuthorizationKind::RoleOnly
        }
    }
}

#[must_use]
pub(crate) const fn authorize_recovered(
    decision: GateDecision,
    input: AuthorizationInput,
) -> Result<(), AuthorizationRefusal> {
    authorize(AuthorizationInput {
        kind: recovery_authorization_kind(decision),
        ..input
    })
}
