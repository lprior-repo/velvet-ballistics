#![forbid(unsafe_code)]

use crate::{RuntimePolicy, WorkflowDigest};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ObligationKind {
    Determinism,
    EffectSafety,
    CapabilityNonMinting,
    Boundedness,
    ReplayEffectSeparation,
    ArtifactValidity,
    IdempotencyClassification,
    RecoveryClassification,
    TaintHandling,
    PolicyBinding,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AssumptionId {
    ExecutorHonorsActionContracts,
    RuntimeReplayEffectSeparation,
    RuntimeRecoverySemantics,
    RuntimeTaintEnforcement,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ObligationClosure {
    StaticProof {
        proof_digest: WorkflowDigest,
    },
    RuntimeValidated {
        verifier_digest: WorkflowDigest,
    },
    RuntimeEvidenced {
        journal_schema_digest: WorkflowDigest,
    },
    OperatorAttested {
        approval_policy_digest: WorkflowDigest,
    },
    ExternalAssumption {
        assumption_id: AssumptionId,
        evidence_digest: WorkflowDigest,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerificationLedgerEntry {
    pub obligation: ObligationKind,
    pub closure: ObligationClosure,
    pub policy_digest: WorkflowDigest,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactVerificationEvidence {
    pub schema_version: u16,
    pub payload_digest: WorkflowDigest,
    pub workflow_digest: WorkflowDigest,
    pub action_contract_digest: WorkflowDigest,
    pub policy_digest: WorkflowDigest,
    pub admission_policy: RuntimePolicy,
    pub verifier_digest: WorkflowDigest,
    pub ledger: [VerificationLedgerEntry; 10],
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArtifactEvidence {
    Unverified,
    Verified(Box<ArtifactVerificationEvidence>),
    Packed(Box<crate::action_pack::PackedArtifactEvidence>),
}
