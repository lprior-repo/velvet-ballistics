#![forbid(unsafe_code)]

use crate::{ActionId, WorkflowDigest};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IdempotencyClass {
    PureDeterministic,
    KeyRequiredDeclared,
    KeyEnforcedByExecutor,
    ProviderEnforced,
    ObservedIdempotent,
    Unknown,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RecoveryClass {
    NoRecoveryNeeded,
    RetrySameKey,
    ReconcileReceipt,
    Compensate,
    ManualGate,
    #[default]
    Blocked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExecutorIdentity {
    FjallRegisterV1,
}

macro_rules! digest_type {
    ($name:ident) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        pub struct $name(WorkflowDigest);
        impl $name {
            pub const fn from_digest(digest: WorkflowDigest) -> Self {
                Self(digest)
            }
            pub const fn digest(self) -> WorkflowDigest {
                self.0
            }
        }
    };
}
digest_type!(ExecutorVersionDigest);
digest_type!(ManifestDigest);
digest_type!(ReceiptSchemaDigest);
digest_type!(ActionPackDigest);
digest_type!(InputDigest);
digest_type!(RequestDigest);
digest_type!(ReceiptDigest);
digest_type!(ConformanceReportDigest);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityScopeSpec {
    pub namespace: u64,
    pub key: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeoutPolicy {
    pub timeout_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionPack {
    pub action: ActionId,
    pub manifest: ManifestDigest,
    pub executor: ExecutorIdentity,
    pub executor_version: ExecutorVersionDigest,
    pub scope: CapabilityScopeSpec,
    pub receipt_schema: ReceiptSchemaDigest,
    pub timeout: TimeoutPolicy,
    pub idempotency: IdempotencyClass,
    pub recovery: RecoveryClass,
    pub duplicate_ticket_test: ConformanceReportDigest,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackedArtifactEvidence {
    pub base: crate::artifact::ArtifactVerificationEvidence,
    pub packs: Box<[ActionPack]>,
}
