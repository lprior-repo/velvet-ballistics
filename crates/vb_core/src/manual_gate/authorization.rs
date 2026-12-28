#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub enum AuthorizationKind {
    Approve,
    BreakGlass,
    RoleOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub enum AuthorizationRefusal {
    WrongRole,
    ReasonRequired,
    EvidenceNotShown,
    SeparationOfDutiesViolation,
    BreakGlassNotAllowed,
    BreakGlassJustificationRequired,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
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
#[cfg_attr(flux, flux_rs::sig(fn(high: bool, distinct: bool) -> bool[high || distinct]))]
pub(crate) const fn separation_applies(high_risk: bool, separation_distinct: bool) -> bool {
    high_risk || separation_distinct
}

/// The one rule for deciding a gate. Each refusal names the first check that
/// failed, in the order written here.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    input.kind == AuthorizationKind::RoleOnly ==> out == (if input.role_matches {
        Ok::<(), AuthorizationRefusal>(()) } else { Err(AuthorizationRefusal::WrongRole) }),
    input.kind == AuthorizationKind::Approve ==> out == (if !input.role_matches { Err(AuthorizationRefusal::WrongRole) }
        else if input.reason_required && !input.has_reason { Err(AuthorizationRefusal::ReasonRequired) }
        else if input.evidence_required && !input.evidence_shown { Err(AuthorizationRefusal::EvidenceNotShown) }
        else if (input.high_risk || input.separation_distinct) && input.requester_is_approver {
            Err(AuthorizationRefusal::SeparationOfDutiesViolation) }
        else { Ok::<(), AuthorizationRefusal>(()) }),
    input.kind == AuthorizationKind::BreakGlass ==> out == (if !input.break_glass_allowed { Err(AuthorizationRefusal::BreakGlassNotAllowed) }
        else if !input.has_justification { Err(AuthorizationRefusal::BreakGlassJustificationRequired) }
        else if (input.high_risk || input.separation_distinct) && input.requester_is_approver {
            Err(AuthorizationRefusal::SeparationOfDutiesViolation) }
        else if input.evidence_required && !input.evidence_shown { Err(AuthorizationRefusal::EvidenceNotShown) }
        else { Ok::<(), AuthorizationRefusal>(()) }),
))]
pub const fn authorize(input: AuthorizationInput) -> Result<(), AuthorizationRefusal> {
    match input.kind {
        AuthorizationKind::RoleOnly => require(input.role_matches, AuthorizationRefusal::WrongRole),
        AuthorizationKind::Approve => authorize_approve(input),
        AuthorizationKind::BreakGlass => authorize_break_glass(input),
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == if holds { Ok::<(), AuthorizationRefusal>(()) } else { Err(refusal) },
))]
const fn require(holds: bool, refusal: AuthorizationRefusal) -> Result<(), AuthorizationRefusal> {
    if holds { Ok(()) } else { Err(refusal) }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == !((input.high_risk || input.separation_distinct) && input.requester_is_approver),
))]
const fn is_separated(input: AuthorizationInput) -> bool {
    !(separation_applies(input.high_risk, input.separation_distinct) && input.requester_is_approver)
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if !input.role_matches { Err(AuthorizationRefusal::WrongRole) }
        else if input.reason_required && !input.has_reason { Err(AuthorizationRefusal::ReasonRequired) }
        else if input.evidence_required && !input.evidence_shown { Err(AuthorizationRefusal::EvidenceNotShown) }
        else if (input.high_risk || input.separation_distinct) && input.requester_is_approver {
            Err(AuthorizationRefusal::SeparationOfDutiesViolation) }
        else { Ok::<(), AuthorizationRefusal>(()) }),
))]
const fn authorize_approve(input: AuthorizationInput) -> Result<(), AuthorizationRefusal> {
    if !input.role_matches {
        Err(AuthorizationRefusal::WrongRole)
    } else if input.reason_required && !input.has_reason {
        Err(AuthorizationRefusal::ReasonRequired)
    } else if input.evidence_required && !input.evidence_shown {
        Err(AuthorizationRefusal::EvidenceNotShown)
    } else {
        require(
            is_separated(input),
            AuthorizationRefusal::SeparationOfDutiesViolation,
        )
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if !input.break_glass_allowed { Err(AuthorizationRefusal::BreakGlassNotAllowed) }
        else if !input.has_justification { Err(AuthorizationRefusal::BreakGlassJustificationRequired) }
        else if (input.high_risk || input.separation_distinct) && input.requester_is_approver {
            Err(AuthorizationRefusal::SeparationOfDutiesViolation) }
        else if input.evidence_required && !input.evidence_shown { Err(AuthorizationRefusal::EvidenceNotShown) }
        else { Ok::<(), AuthorizationRefusal>(()) }),
))]
const fn authorize_break_glass(input: AuthorizationInput) -> Result<(), AuthorizationRefusal> {
    if !input.break_glass_allowed {
        Err(AuthorizationRefusal::BreakGlassNotAllowed)
    } else if !input.has_justification {
        Err(AuthorizationRefusal::BreakGlassJustificationRequired)
    } else if !is_separated(input) {
        Err(AuthorizationRefusal::SeparationOfDutiesViolation)
    } else {
        require(
            !input.evidence_required || input.evidence_shown,
            AuthorizationRefusal::EvidenceNotShown,
        )
    }
}
