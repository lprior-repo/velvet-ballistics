#![forbid(unsafe_code)]

use crate::action_pack::CapabilityScopeSpec;
use crate::capability::Capability;
pub use crate::capability_grant_authority::ScopedGrantAuthority;
use crate::manual_gate::{ApproverId, BoundApprovalReceipt, GateDigest};
use crate::{ActionTicket, WorkflowDigest};
use serde::{Deserialize, Serialize};

#[path = "capability_grant_verify.rs"]
mod verify;

pub use verify::GrantError;

pub const MAX_REVOKED_IDS: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(transparent)]
pub struct GrantId(u64);

impl GrantId {
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(transparent)]
pub struct GrantTimeMs(u64);

impl GrantTimeMs {
    #[must_use]
    pub const fn new(millis: u64) -> Self {
        Self(millis)
    }

    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(transparent)]
pub struct RevocationEpoch(u64);

impl RevocationEpoch {
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GrantSignature {
    high: [u8; 32],
    low: [u8; 32],
}

impl GrantSignature {
    #[must_use]
    pub fn from_bytes(bytes: [u8; 64]) -> Self {
        let mut high = [0u8; 32];
        let mut low = [0u8; 32];
        let mut source = bytes.into_iter();
        for slot in high.iter_mut().chain(low.iter_mut()) {
            if let Some(byte) = source.next() {
                *slot = byte;
            }
        }
        Self { high, low }
    }

    #[must_use]
    pub fn as_bytes(self) -> [u8; 64] {
        let mut out = [0u8; 64];
        let mut source = [self.high, self.low].into_iter().flatten();
        for slot in out.iter_mut() {
            if let Some(byte) = source.next() {
                *slot = byte;
            }
        }
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
#[non_exhaustive]
pub enum GrantAdmissionMode {
    StrictExact = 0,
    StrictNarrow = 1,
    ProdDefault = 2,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScopedGrant {
    pub id: GrantId,
    pub issuer: ApproverId,
    pub subject: ApproverId,
    pub artifact: WorkflowDigest,
    pub ticket: ActionTicket,
    pub capability: Capability,
    pub scope: CapabilityScopeSpec,
    pub mode: GrantAdmissionMode,
    pub issued_at: GrantTimeMs,
    pub expires_at: GrantTimeMs,
    pub delegable: bool,
    pub delegated_from: Option<GrantId>,
    pub revocation_epoch: RevocationEpoch,
    pub break_glass: bool,
    pub approval_receipt: GateDigest,
    pub signature: Option<GrantSignature>,
    #[serde(skip)]
    authority: ScopedGrantAuthority,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScopedGrantParams {
    pub id: GrantId,
    pub issuer: ApproverId,
    pub subject: ApproverId,
    pub capability: Capability,
    pub scope: CapabilityScopeSpec,
    pub mode: GrantAdmissionMode,
    pub issued_at: GrantTimeMs,
    pub expires_at: GrantTimeMs,
    pub delegable: bool,
    pub delegated_from: Option<GrantId>,
    pub revocation_epoch: RevocationEpoch,
    pub break_glass: bool,
    pub approval_receipt: GateDigest,
    pub signature: Option<GrantSignature>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrantDispatchContext {
    pub artifact: WorkflowDigest,
    pub ticket: ActionTicket,
    pub declared_scope: CapabilityScopeSpec,
    pub expected_issuer: ApproverId,
    pub expected_subject: ApproverId,
    pub now_ms: GrantTimeMs,
    pub min_epoch: RevocationEpoch,
    pub can_suspend_at_missing_grant_gates: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScopedDispatch<'a> {
    pub scoped: &'a ScopedGrant,
    pub dispatch: &'a GrantDispatchContext,
    pub revoked_ids: &'a [GrantId],
    pub gate_approval: Option<&'a BoundApprovalReceipt>,
}

impl<'a> ScopedDispatch<'a> {
    #[must_use]
    pub const fn new(
        scoped: &'a ScopedGrant,
        dispatch: &'a GrantDispatchContext,
        revoked_ids: &'a [GrantId],
    ) -> Self {
        Self {
            scoped,
            dispatch,
            revoked_ids,
            gate_approval: None,
        }
    }

    #[must_use]
    pub const fn with_gate_approval(mut self, approval: &'a BoundApprovalReceipt) -> Self {
        self.gate_approval = Some(approval);
        self
    }
}

#[path = "capability_grant/dispatch_context.rs"]
mod dispatch_context;

#[cfg(test)]
#[path = "capability_grant_tests.rs"]
mod tests;
