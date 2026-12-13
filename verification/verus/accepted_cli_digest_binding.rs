// `admit_artifact_run_with_certificate_floor` (chunk_005_admit_core.rs:67-89),
// `WorkflowDigest` at crates/vb_core/src/ids/parts/chunk_001_custom_types.rs:191-193)
//                                       crates/vb_storage/src/admission.rs:24-35)
//                                       at crates/vb_runtime/src/admission/parts/chunk_002_records.rs:2-13)
// `verify_admission_digest` chunk_005_admit_core.rs:132-141)
// `artifact.verification.digest` chunk_005_admit_core.rs:142-149)
// `RunAdmission::new` chunk_002_records.rs:23-41)
//                                       at chunk_002_records.rs:115-118)
use vstd::prelude::*;

verus! {

#[path = "extern_accepted_cli_digest_binding.rs"]
mod production;

pub use production::{
    SpecAcceptedArtifact,
    SpecRunAdmission,
    SpecVerificationProof,
    SpecWorkflowDigest,
    production_artifact_digest_eq_header,
    production_proof_digest_eq_artifact,
    production_run_admission_artifact_digest,
    production_run_admission_new_digest,
};

pub open spec fn digest_binding_total(
    source_digest: int,
    artifact_digest: int,
    header_digest: int,
    event_digest: int,
    admission_digest: int,
) -> bool {
    &&& source_digest == artifact_digest
    &&& artifact_digest == header_digest
    &&& header_digest == event_digest
    &&& event_digest == admission_digest
}

pub open spec fn digest_mismatch_rejects(
    source_digest: int,
    artifact_digest: int,
    header_digest: int,
    event_digest: int,
    admission_digest: int,
) -> bool {
    !digest_binding_total(
        source_digest,
        artifact_digest,
        header_digest,
        event_digest,
        admission_digest,
    )
}

// `verify_admission_digest` at chunk_005_admit_core.rs:132-141.
pub fn production_artifact_digest_eq_header_exec(
    artifact: &production::SpecAcceptedArtifact,
    header_digest: production::SpecWorkflowDigest,
) -> bool {
    production::production_artifact_digest_eq_header(artifact, header_digest)
}

// `verify_admission_digest` at chunk_005_admit_core.rs:142-149.
pub fn production_proof_digest_eq_artifact_exec(
    artifact: &production::SpecAcceptedArtifact,
) -> bool {
    production::production_proof_digest_eq_artifact(artifact)
}

// chunk_002_records.rs:23-41.
pub fn production_run_admission_new_digest_exec(
    digest: production::SpecWorkflowDigest,
) -> production::SpecRunAdmission {
    production::production_run_admission_new_digest(digest)
}

// chunk_002_records.rs:115-118.
pub fn production_run_admission_artifact_digest_exec(
    admission: &production::SpecRunAdmission,
) -> production::SpecWorkflowDigest {
    production::production_run_admission_artifact_digest(admission)
}

// at chunk_005_admit_core.rs:132-141:
pub assume_specification[ production::production_artifact_digest_eq_header ](
    artifact: &production::SpecAcceptedArtifact,
    header_digest: production::SpecWorkflowDigest,
) -> (r: bool)
    ensures
        r == (artifact.digest == header_digest || artifact.source_digest == header_digest),
;

// at chunk_005_admit_core.rs:142-149:
pub assume_specification[ production::production_proof_digest_eq_artifact ](
    artifact: &production::SpecAcceptedArtifact,
) -> (r: bool)
    ensures
        r == (artifact.verification.digest == artifact.digest),
;

// Mirrors `RunAdmission::new` at chunk_002_records.rs:23-41; the
pub assume_specification[ production::production_run_admission_new_digest ](
    digest: production::SpecWorkflowDigest,
) -> (admission: production::SpecRunAdmission)
    ensures
        admission.artifact_digest == digest,
;

// Mirrors `RunAdmission::artifact_digest` at chunk_002_records.rs:115-118,
pub assume_specification[ production::production_run_admission_artifact_digest ](
    admission: &production::SpecRunAdmission,
) -> (r: production::SpecWorkflowDigest)
    ensures
        r == admission.artifact_digest,
;

pub proof fn proof_total_binding_implies_all_equal(
    artifact: production::SpecAcceptedArtifact,
    header_digest: production::SpecWorkflowDigest,
    admission: production::SpecRunAdmission,
)
    requires
        digest_binding_total(
            artifact.source_digest.0 as int,
            artifact.digest.0 as int,
            header_digest.0 as int,
            artifact.verification.digest.0 as int,
            admission.artifact_digest.0 as int,
        ),
    ensures
        artifact.source_digest.0 as int == artifact.digest.0 as int,
        artifact.source_digest.0 as int == header_digest.0 as int,
        artifact.source_digest.0 as int == artifact.verification.digest.0 as int,
        artifact.source_digest.0 as int == admission.artifact_digest.0 as int,
{
    reveal(digest_binding_total);
    assert(artifact.source_digest.0 as int == artifact.digest.0 as int);
    assert(artifact.digest.0 as int == header_digest.0 as int);
    assert(header_digest.0 as int == artifact.verification.digest.0 as int);
    assert(artifact.verification.digest.0 as int == admission.artifact_digest.0 as int);
    assert(artifact.source_digest.0 as int == header_digest.0 as int);
    assert(artifact.source_digest.0 as int == artifact.verification.digest.0 as int);
    assert(artifact.source_digest.0 as int == admission.artifact_digest.0 as int);
}

pub proof fn proof_any_pairwise_mismatch_rejects(
    artifact: production::SpecAcceptedArtifact,
    header_digest: production::SpecWorkflowDigest,
    admission: production::SpecRunAdmission,
)
    requires
        artifact.source_digest.0 != artifact.digest.0 || artifact.digest.0 != header_digest.0
            || header_digest.0 != artifact.verification.digest.0 || artifact.verification.digest.0
            != admission.artifact_digest.0,
    ensures
        digest_mismatch_rejects(
            artifact.source_digest.0 as int,
            artifact.digest.0 as int,
            header_digest.0 as int,
            artifact.verification.digest.0 as int,
            admission.artifact_digest.0 as int,
        ),
{
    reveal(digest_mismatch_rejects);
    reveal(digest_binding_total);
    let valid = digest_binding_total(
        artifact.source_digest.0 as int,
        artifact.digest.0 as int,
        header_digest.0 as int,
        artifact.verification.digest.0 as int,
        admission.artifact_digest.0 as int,
    );
    assert(!valid);
}

pub proof fn proof_admitted_digest_matches_run_header(
    artifact: production::SpecAcceptedArtifact,
    header_digest: production::SpecWorkflowDigest,
    admission: production::SpecRunAdmission,
)
    requires
//     `verify_admission_digest` (chunk_005_admit_core.rs:132-141).
//     `verify_admission_digest` (chunk_005_admit_core.rs:142-149).

        artifact.digest == header_digest || artifact.source_digest == header_digest,
        artifact.verification.digest == artifact.digest,
        admission.artifact_digest == artifact.digest,
    ensures
        admission.artifact_digest.0 as int == artifact.digest.0 as int,
        admission.artifact_digest.0 as int == artifact.verification.digest.0 as int,
{
    assert(admission.artifact_digest == artifact.digest);
    assert(artifact.verification.digest == artifact.digest);
    assert(admission.artifact_digest == artifact.verification.digest);
}

pub fn exec_witness_digest_binding_happy_path(canonical: production::SpecWorkflowDigest) -> (result:
    bool)
    ensures
        result == true,
{
    let artifact = production::SpecAcceptedArtifact {
        digest: canonical,
        source_digest: canonical,
        policy_digest: canonical,
        verification: production::SpecVerificationProof { digest: canonical },
    };
    let inv2 = production::production_artifact_digest_eq_header(&artifact, canonical);
    let inv3 = production::production_proof_digest_eq_artifact(&artifact);
    let admission = production::production_run_admission_new_digest(canonical);
    let adm_digest = production::production_run_admission_artifact_digest(&admission);
    assert(inv2 == true);
    assert(inv3 == true);
    assert(adm_digest == canonical);
    true
}

pub fn exec_witness_digest_mismatch_rejected(
    artifact_digest: production::SpecWorkflowDigest,
    proof_digest: production::SpecWorkflowDigest,
) -> (result: bool)
    requires
        artifact_digest != proof_digest,
    ensures
        result == false,
{
    let artifact = production::SpecAcceptedArtifact {
        digest: artifact_digest,
        source_digest: artifact_digest,
        policy_digest: artifact_digest,
        verification: production::SpecVerificationProof { digest: proof_digest },
    };
    let r = production::production_proof_digest_eq_artifact(&artifact);
    assert(r == false);
    r
}

pub fn exec_witness_header_mismatch_rejected(
    artifact_digest: production::SpecWorkflowDigest,
    source_digest: production::SpecWorkflowDigest,
    header_digest: production::SpecWorkflowDigest,
) -> (result: bool)
    requires
        artifact_digest != header_digest,
        source_digest != header_digest,
    ensures
        result == false,
{
    let artifact = production::SpecAcceptedArtifact {
        digest: artifact_digest,
        source_digest,
        policy_digest: artifact_digest,
        verification: production::SpecVerificationProof { digest: artifact_digest },
    };
    let r = production::production_artifact_digest_eq_header(&artifact, header_digest);
    assert(r == false);
    r
}

pub fn exec_witness_round_trip_binding(canonical: production::SpecWorkflowDigest) -> (result: bool)
    ensures
        result == true,
{
    let artifact = production::SpecAcceptedArtifact {
        digest: canonical,
        source_digest: canonical,
        policy_digest: canonical,
        verification: production::SpecVerificationProof { digest: canonical },
    };
    let admission = production::production_run_admission_new_digest(canonical);
    let inv2 = production::production_artifact_digest_eq_header(&artifact, canonical);
    let inv3 = production::production_proof_digest_eq_artifact(&artifact);
    let adm_digest = production::production_run_admission_artifact_digest(&admission);
    assert(inv2 == true);
    assert(inv3 == true);
    assert(adm_digest == canonical);
    true
}

fn main() {
}

}
