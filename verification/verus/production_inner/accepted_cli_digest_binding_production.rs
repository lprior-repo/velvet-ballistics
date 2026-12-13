// DRIFT POLICY: `crates/vb_runtime/src/admission/parts/chunk_002_records.rs:2-13`
//                + `crates/vb_runtime/src/admission/parts/chunk_005_admit_core.rs:67-106,132-149,184-200`
//   - `WorkflowDigest`           <- crates/vb_core/src/ids/parts/chunk_001_custom_types.rs:182-194
//   - `AcceptedArtifact`         <- crates/vb_storage/src/admission.rs:24-35
//   - `RunAdmission`             <- crates/vb_runtime/src/admission/parts/chunk_002_records.rs:2-13
//   - `RunAdmission::new`        <- crates/vb_runtime/src/admission/parts/chunk_002_records.rs:23-41
//   - `RunAdmission::artifact_digest`
//                                   <- crates/vb_runtime/src/admission/parts/chunk_002_records.rs:115-118
//                                      crates/vb_runtime/src/admission/parts/chunk_005_admit_core.rs:132-149
//                                      crates/vb_runtime/src/admission/parts/chunk_005_admit_core.rs:184-200
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

#[derive(Clone, Copy)]
pub struct SpecWorkflowDigest(pub u64);

#[derive(Clone, Copy)]
pub enum SpecRuntimePolicy {
    Strict,
    Journaled,
    Relaxed,
    Other,
}

#[derive(Clone, Copy)]
pub struct SpecVerificationProof {
    pub digest: SpecWorkflowDigest,
}

#[derive(Clone, Copy)]
pub struct SpecAcceptedArtifact {
    pub digest: SpecWorkflowDigest,
    pub source_digest: SpecWorkflowDigest,
    pub policy_digest: SpecWorkflowDigest,
    pub verification: SpecVerificationProof,
}

#[derive(Clone, Copy)]
pub struct SpecRunAdmission {
    pub artifact_digest: SpecWorkflowDigest,
}

// at `crates/vb_runtime/src/admission/parts/chunk_005_admit_core.rs:132-141`:
// `verification/verus/production_inner/admission_artifact_production.rs:200-202`
#[verifier::external]
pub fn production_artifact_digest_eq_header(
    artifact: &SpecAcceptedArtifact,
    header_digest: SpecWorkflowDigest,
) -> bool {
    artifact.digest.0 == header_digest.0 || artifact.source_digest.0 == header_digest.0
}

// at `crates/vb_runtime/src/admission/parts/chunk_005_admit_core.rs:142-149`:
#[verifier::external]
pub fn production_proof_digest_eq_artifact(artifact: &SpecAcceptedArtifact) -> bool {
    artifact.verification.digest.0 == artifact.digest.0
}

#[verifier::external]
pub fn production_run_admission_new_digest(digest: SpecWorkflowDigest) -> SpecRunAdmission {
    SpecRunAdmission {
        artifact_digest: digest,
    }
}

#[verifier::external]
pub fn production_run_admission_artifact_digest(
    admission: &SpecRunAdmission,
) -> SpecWorkflowDigest {
    admission.artifact_digest
}

// `crates/vb_runtime/src/admission/parts/chunk_005_admit_core.rs:132-149`
#[verifier::external]
pub fn production_digest_binding_total(
    source: SpecWorkflowDigest,
    artifact: SpecWorkflowDigest,
    header: SpecWorkflowDigest,
    event: SpecWorkflowDigest,
    admission: SpecWorkflowDigest,
) -> bool {
    source.0 == artifact.0
        && artifact.0 == header.0
        && header.0 == event.0
        && event.0 == admission.0
}
