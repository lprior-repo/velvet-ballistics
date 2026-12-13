//   - `vb_core::ids::WorkflowDigest`             (crates/vb_core/src/ids/parts/chunk_001_custom_types.rs:191-193)
// Production `crates/vb_core/src/ids/parts/chunk_001_custom_types.rs:191-193`
//   - `vb_core::ids::ActionId`                   (crates/vb_core/src/ids/mod.rs:52)
//                                                 (crates/vb_storage/src/admission/proof.rs:4-8)
//   - `vb_storage::admission::VerificationProof` (crates/vb_storage/src/admission/proof.rs:36-49)
//   - `vb_storage::admission::AcceptedArtifact`   (crates/vb_storage/src/admission.rs:24-35)
//                                                 (crates/vb_storage/src/admission/proof.rs:63-78)
//                                                 (crates/vb_storage/src/admission/verification.rs:33-45)
//   - `vb_core::artifact::ObligationKind`        (crates/vb_core/src/artifact.rs:7-18)
//   - `vb_core::artifact::AssumptionId`          (crates/vb_core/src/artifact.rs:21-26)
//   - `vb_core::artifact::ObligationClosure`     (crates/vb_core/src/artifact.rs:29-46)
//                                                 (crates/vb_core/src/artifact.rs:49-53)
//                                                 (crates/vb_core/src/artifact.rs:56-65)
//   - `vb_core::artifact::ArtifactEvidence`      (crates/vb_core/src/artifact.rs:68-72)
//                                                 (crates/vb_core/src/action_pack.rs:81-84)
//   - `vb_core::policy::RuntimePolicy`           (crates/vb_core/src/policy.rs:128-132)
// DRIFT POLICY: This file MUST be regenerated whenever the production
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

// `crates/vb_core/src/ids/parts/chunk_001_custom_types.rs:191-193`. Production is
#[derive(Clone, Copy)]
pub struct WorkflowDigest(pub u64);

// `crates/vb_core/src/ids/mod.rs:52` (`numeric_id!` invocation; macro at `crates/vb_core/src/ids/mod.rs:7-35`). Production is
#[derive(Clone, Copy)]
pub struct ActionId(pub u16);

// Production `crates/vb_storage/src/admission/proof.rs:4-8`
// `crates/vb_storage/src/admission/proof.rs:4-8`. Production `message` is
#[derive(Clone)]
pub struct VerificationWarning {
    pub code: u32,
    pub message: String,
    pub gate: u8,
}

// Production `crates/vb_core/src/policy.rs:128-132`
// `crates/vb_core/src/policy.rs:128-132`. Production carries
#[derive(Clone, Copy)]
pub enum RuntimePolicy {
    Strict,
    Journaled,
    Relaxed,
}

// Production `crates/vb_core/src/artifact.rs:7-18`
// `crates/vb_core/src/artifact.rs:7-18`. All ten obligations in
#[derive(Clone, Copy)]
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

// Production `crates/vb_core/src/artifact.rs:21-26`
// `crates/vb_core/src/artifact.rs:21-26`. All four assumptions in
#[derive(Clone, Copy)]
pub enum AssumptionId {
    ExecutorHonorsActionContracts,
    RuntimeReplayEffectSeparation,
    RuntimeRecoverySemantics,
    RuntimeTaintEnforcement,
}

// Production `crates/vb_core/src/artifact.rs:29-46`
// `crates/vb_core/src/artifact.rs:29-46`. All five closures in production
#[derive(Clone, Copy)]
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

// Production `crates/vb_core/src/artifact.rs:49-53`
// `crates/vb_core/src/artifact.rs:49-53`.
#[derive(Clone, Copy)]
pub struct VerificationLedgerEntry {
    pub obligation: ObligationKind,
    pub closure: ObligationClosure,
    pub policy_digest: WorkflowDigest,
}

// Production `crates/vb_core/src/artifact.rs:56-65`
// `crates/vb_core/src/artifact.rs:56-65`. The `ledger` carries all ten
#[derive(Clone)]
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

// Production `crates/vb_core/src/artifact.rs:68-72`
// `crates/vb_core/src/artifact.rs:68-72`. All three variants in
// `crates/vb_storage/src/admission/verification.rs:100-110`.
#[derive(Clone)]
pub enum ArtifactEvidence {
    Unverified,
    Verified(Box<ArtifactVerificationEvidence>),
    Packed(Box<PackedArtifactEvidence>),
}

// Production `ActionPack` (crates/vb_core/src/action_pack.rs:67-78)
#[derive(Clone, Copy)]
pub struct ActionPack(pub ());

// Production `crates/vb_core/src/action_pack.rs:81-84`
// `crates/vb_core/src/action_pack.rs:81-84`. Production `packs` is
#[derive(Clone)]
pub struct PackedArtifactEvidence {
    pub base: ArtifactVerificationEvidence,
    pub packs: Vec<ActionPack>,
}

// `crates/vb_storage/src/admission/proof.rs:36-49`. All 12 production fields
pub struct VerificationProof {
    pub digest: WorkflowDigest,
    pub gate_count: u8,
    pub durable: bool,
    pub bounded_claimed: bool,
    pub taint_safe_claimed: bool,
    pub retry_safe_claimed: bool,
    pub idempotency_verified_claimed: bool,
    pub replayable_claimed: bool,
    pub idempotency_keyed: Vec<ActionId>,
    pub idempotency_attested: Vec<ActionId>,
    pub warnings: Vec<VerificationWarning>,
    pub evidence: ArtifactEvidence,
}

// `crates/vb_storage/src/admission.rs:24-35`. The 4 digest fields
pub struct AcceptedArtifact {
    pub digest: WorkflowDigest,
    pub source_digest: WorkflowDigest,
    pub policy_digest: WorkflowDigest,
    pub verification: VerificationProof,
}

// `crates/vb_storage/src/admission/proof.rs:63-78` forces gate_count 0,
// admission/proof.rs:82-98, which also leaves the idempotency slices and
// `crates/vb_storage/src/admission/verification.rs:33-45` then sets
// `submit_artifact_with_contracts` (`crates/vb_storage/src/admission.rs:51-59`) performs no
// `submit_prepared_artifact` (`crates/vb_storage/src/admission.rs:61-78`) which owns the Strict
// `crates/vb_storage/src/admission/verification.rs:56-84`, which
// at `crates/vb_runtime/src/admission/artifact_envelope_tests.rs:183-229`),
// after `checked_evidence_schema` at verification.rs:98-110 has
// `crates/vb_runtime/src/admission/parts/chunk_003_stores.rs:59-76`)
#[verifier::external]
pub fn proof_matches_prepared_shape(proof: &VerificationProof) -> bool {
    proof.gate_count == 0
        && !proof.durable
        && proof.bounded_claimed
        && !proof.taint_safe_claimed
        && !proof.retry_safe_claimed
        && proof.idempotency_verified_claimed
        && !proof.replayable_claimed
        && proof.idempotency_keyed.is_empty()
        && proof.idempotency_attested.is_empty()
        && proof.warnings.is_empty()
        && evidence_is_verified_at_current_schema(&proof.evidence)
}

// `crates/vb_storage/src/admission/verification.rs:98-110`, which
// constant at `crates/vb_storage/src/admission/verification.rs:9`,
fn evidence_is_verified_at_current_schema(evidence: &ArtifactEvidence) -> bool {
    match evidence {
        ArtifactEvidence::Verified(inner) => inner.schema_version == 3,
        _ => false,
    }
}

// Model equality wrapper for derived `PartialEq` on production `WorkflowDigest`
// at `crates/vb_core/src/ids/parts/chunk_001_custom_types.rs:191-193`; production has no `digest_eq` function.
#[verifier::external]
pub fn digest_eq(a: &WorkflowDigest, b: &WorkflowDigest) -> bool {
    a.0 == b.0
}

// `crates/vb_storage/src/admission/digest.rs:21-26`. Returns `true` iff
#[verifier::external]
pub fn artifact_digest_bound(artifact: &AcceptedArtifact) -> bool {
    digest_eq(&artifact.digest, &artifact.verification.digest)
}
