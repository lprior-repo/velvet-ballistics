#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(verus_keep_ghost), derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[repr(u8)]
pub enum GateDecision {
    Approve = 0,
    Deny = 1,
    RequestMoreEvidence = 2,
    Delegate = 3,
    BreakGlass = 4,
}
