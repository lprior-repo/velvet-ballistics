#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthorizationKind {
    Approve,
    BreakGlass,
    RoleOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthorizationRefusal {
    WrongRole,
    ReasonRequired,
    EvidenceNotShown,
    SeparationOfDutiesViolation,
    BreakGlassNotAllowed,
    BreakGlassJustificationRequired,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthorizationInput {
    pub kind: AuthorizationKind,
    pub high_risk: bool,
    pub separation_distinct: bool,
    pub requester_is_approver: bool,
    pub role_matches: bool,
    pub break_glass_allowed: bool,
    pub has_justification: bool,
    pub evidence_shown: bool,
    pub evidence_required: bool,
    pub has_reason: bool,
    pub reason_required: bool,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (high_risk || separation_distinct),
))]
#[must_use]
pub(crate) const fn separation_applies(high_risk: bool, separation_distinct: bool) -> bool {
    high_risk || separation_distinct
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out.is_ok() ==> (input.kind == AuthorizationKind::RoleOnly
        || !((input.high_risk || input.separation_distinct) && input.requester_is_approver)),
))]
pub fn authorize(input: AuthorizationInput) -> Result<(), AuthorizationRefusal> {
    match input.kind {
        AuthorizationKind::RoleOnly => require_role(input),
        AuthorizationKind::Approve => authorize_approve(input),
        AuthorizationKind::BreakGlass => authorize_break_glass(input),
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out.is_ok() == input.role_matches,
))]
fn require_role(input: AuthorizationInput) -> Result<(), AuthorizationRefusal> {
    if input.role_matches {
        Ok(())
    } else {
        Err(AuthorizationRefusal::WrongRole)
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out.is_ok() ==> (input.role_matches
        && (!input.reason_required || input.has_reason)
        && (!input.evidence_required || input.evidence_shown)
        && !((input.high_risk || input.separation_distinct) && input.requester_is_approver)),
))]
fn authorize_approve(input: AuthorizationInput) -> Result<(), AuthorizationRefusal> {
    if !input.role_matches {
        return Err(AuthorizationRefusal::WrongRole);
    }
    if input.reason_required && !input.has_reason {
        return Err(AuthorizationRefusal::ReasonRequired);
    }
    if input.evidence_required && !input.evidence_shown {
        return Err(AuthorizationRefusal::EvidenceNotShown);
    }
    require_separation(input)
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out.is_ok() ==> (input.break_glass_allowed
        && input.has_justification
        && (!input.evidence_required || input.evidence_shown)
        && !((input.high_risk || input.separation_distinct) && input.requester_is_approver)),
))]
fn authorize_break_glass(input: AuthorizationInput) -> Result<(), AuthorizationRefusal> {
    if !input.break_glass_allowed {
        return Err(AuthorizationRefusal::BreakGlassNotAllowed);
    }
    if !input.has_justification {
        return Err(AuthorizationRefusal::BreakGlassJustificationRequired);
    }
    match require_separation(input) {
        Ok(()) => {}
        Err(refusal) => return Err(refusal),
    }
    if input.evidence_required && !input.evidence_shown {
        return Err(AuthorizationRefusal::EvidenceNotShown);
    }
    Ok(())
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out.is_ok() ==> !((input.high_risk || input.separation_distinct) && input.requester_is_approver),
))]
fn require_separation(input: AuthorizationInput) -> Result<(), AuthorizationRefusal> {
    if separation_applies(input.high_risk, input.separation_distinct) && input.requester_is_approver
    {
        return Err(AuthorizationRefusal::SeparationOfDutiesViolation);
    }
    Ok(())
}
