#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

use vb_core::manual_gate::{
    AuthorizationInput, AuthorizationKind, AuthorizationRefusal, GateDecision, authorize,
};

/// Re-authorize a legacy decision reconstructed during recovery.
///
/// Non-approving decisions still require the role-only check. Approval and
/// break-glass decisions use the same authorization rule as live evaluation.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == match decision {
        GateDecision::Approve => AuthorizationKind::Approve,
        GateDecision::BreakGlass => AuthorizationKind::BreakGlass,
        _ => AuthorizationKind::RoleOnly,
    },
))]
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

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out.is_ok() <==> match decision {
        GateDecision::Approve => input.role_matches
            && (!input.reason_required || input.has_reason)
            && (!input.evidence_required || input.evidence_shown)
            && !((input.high_risk || input.separation_distinct) && input.requester_is_approver),
        GateDecision::BreakGlass => input.break_glass_allowed && input.has_justification
            && (!input.evidence_required || input.evidence_shown)
            && !((input.high_risk || input.separation_distinct) && input.requester_is_approver),
        _ => input.role_matches,
    },
))]
#[must_use = "a recovered decision must be authorized before replay"]
pub(crate) const fn authorize_recovered(
    decision: GateDecision,
    input: AuthorizationInput,
) -> Result<(), AuthorizationRefusal> {
    authorize(AuthorizationInput {
        kind: recovery_authorization_kind(decision),
        ..input
    })
}
