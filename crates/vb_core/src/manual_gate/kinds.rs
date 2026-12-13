use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum RiskClass {
    Low = 0,
    Medium = 1,
    High = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum SeparationOfDuties {
    Disabled = 0,
    DistinctFromRequester = 1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum OperatorTrust {
    LocalSocketClaim = 0,
    InProcessCaller = 1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum GateDecision {
    Approve = 0,
    Deny = 1,
    RequestMoreEvidence = 2,
    Delegate = 3,
    BreakGlass = 4,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum GateOutcome {
    Approved = 0,
    Denied = 1,
    MoreEvidenceRequested = 2,
    Delegated = 3,
    BreakGlassApproved = 4,
    Escalated = 5,
}

impl GateOutcome {
    #[must_use]
    pub const fn from_decision(decision: GateDecision) -> Self {
        match decision {
            GateDecision::Approve => Self::Approved,
            GateDecision::Deny => Self::Denied,
            GateDecision::RequestMoreEvidence => Self::MoreEvidenceRequested,
            GateDecision::Delegate => Self::Delegated,
            GateDecision::BreakGlass => Self::BreakGlassApproved,
        }
    }
}
