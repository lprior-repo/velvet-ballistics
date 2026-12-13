// `ArtifactEnvelopeError` discriminant set (`crates/vb_runtime/src/admission/parts/chunk_001_types_errors_traits.rs:5-40`, 12 variants) and a pure
// `crates/vb_runtime/src/admission/parts/chunk_001_types_errors_traits.rs:5-40`: there was no bridge
use vstd::prelude::*;

verus! {

#[path = "extern_accepted_artifact_admission_decision.rs"]
mod production;

pub use production::{
    admission_decision,
    admission_decision_ok,
    SpecAdmissionError,
    SpecAdmissionOutcome,
    SpecArtifactEnvelopeError,
};

// `crates/vb_runtime/src/admission/parts/chunk_004_validation.rs:33-56`, collapsed so the 9
pub open spec fn spec_outcome_error(err: SpecArtifactEnvelopeError) -> SpecAdmissionError {
    match err {
        SpecArtifactEnvelopeError::ArtifactNotFound => {
            SpecAdmissionError::StrictAdmissionMissingArtifact
        },
        SpecArtifactEnvelopeError::PostcardDecodeFailed => {
            SpecAdmissionError::MalformedAcceptedArtifact
        },
        SpecArtifactEnvelopeError::ArtifactEvidenceInvalid => {
            SpecAdmissionError::InvalidVerificationProof
        },
        SpecArtifactEnvelopeError::InvalidGateCount => SpecAdmissionError::InvalidVerificationProof,
        SpecArtifactEnvelopeError::MissingRequiredProofFlagBounded => {
            SpecAdmissionError::InvalidVerificationProof
        },
        SpecArtifactEnvelopeError::MissingRequiredProofFlagTaintSafe => {
            SpecAdmissionError::InvalidVerificationProof
        },
        SpecArtifactEnvelopeError::MissingRequiredProofFlagRetrySafe => {
            SpecAdmissionError::InvalidVerificationProof
        },
        SpecArtifactEnvelopeError::MissingRequiredProofFlagDurable => {
            SpecAdmissionError::InvalidVerificationProof
        },
        SpecArtifactEnvelopeError::MissingRequiredProofFlagReplayable => {
            SpecAdmissionError::InvalidVerificationProof
        },
        SpecArtifactEnvelopeError::MissingRequiredProofFlagIdempotencyVerified => {
            SpecAdmissionError::InvalidVerificationProof
        },
        SpecArtifactEnvelopeError::MissingIdempotencyAttestation => {
            SpecAdmissionError::InvalidVerificationProof
        },
        SpecArtifactEnvelopeError::ArtifactDigestMismatch => SpecAdmissionError::DigestMismatch,
    }
}

// `crates/vb_runtime/src/admission/parts/chunk_005_admit_core.rs:50-50`: "On error, no run
pub open spec fn spec_outcome_rejects(err: SpecArtifactEnvelopeError) -> bool {
    !spec_outcome_admitted(err)
}

pub open spec fn spec_outcome_admitted(err: SpecArtifactEnvelopeError) -> bool {
    false
}

// (production: crates/vb_runtime/src/admission/parts/chunk_005_admit_core.rs:50-50 — no ack on rejection).
pub open spec fn spec_outcome_acknowledged(err: SpecArtifactEnvelopeError) -> bool {
    false
}

// crates/vb_runtime/src/admission/parts/chunk_005_admit_core.rs:50-50 — no run state on rejection).
pub open spec fn spec_outcome_run_state_inserted(err: SpecArtifactEnvelopeError) -> bool {
    false
}

// `admission_from_artifact` `crates/vb_runtime/src/admission/parts/chunk_005_admit_core.rs:199-215`,
pub open spec fn spec_outcome_admitted_ok() -> bool {
    true
}

pub open spec fn spec_outcome_acknowledged_ok() -> bool {
    true
}

pub open spec fn spec_outcome_run_state_inserted_ok() -> bool {
    true
}

pub open spec fn spec_outcome_error_ok() -> SpecAdmissionError {
    SpecAdmissionError::NoError
}

pub assume_specification[ production::admission_decision ](
    err: SpecArtifactEnvelopeError,
) -> (result: SpecAdmissionOutcome)
    ensures
        result.error == spec_outcome_error(err),
        result.admitted == spec_outcome_admitted(err),
        result.acknowledged == spec_outcome_acknowledged(err),
        result.run_state_inserted == spec_outcome_run_state_inserted(err),
        !result.admitted,
        !result.acknowledged,
        !result.run_state_inserted,
        result.error != SpecAdmissionError::NoError,
;

pub assume_specification[ production::admission_decision_ok ]() -> (result: SpecAdmissionOutcome)
    ensures
        result.error == spec_outcome_error_ok(),
        result.admitted == spec_outcome_admitted_ok(),
        result.acknowledged == spec_outcome_acknowledged_ok(),
        result.run_state_inserted == spec_outcome_run_state_inserted_ok(),
        result.admitted,
        result.acknowledged,
        result.run_state_inserted,
        result.error == SpecAdmissionError::NoError,
;

pub exec fn checked_admission_decision(err: SpecArtifactEnvelopeError) -> (result:
    SpecAdmissionOutcome)
    ensures
        result.error == spec_outcome_error(err),
        result.admitted == spec_outcome_admitted(err),
        result.acknowledged == spec_outcome_acknowledged(err),
        result.run_state_inserted == spec_outcome_run_state_inserted(err),
        !result.admitted,
        !result.acknowledged,
        !result.run_state_inserted,
        result.error != SpecAdmissionError::NoError,
{
    let result = admission_decision(err);
    assert(result.error == spec_outcome_error(err));
    assert(result.admitted == spec_outcome_admitted(err));
    assert(result.acknowledged == spec_outcome_acknowledged(err));
    assert(result.run_state_inserted == spec_outcome_run_state_inserted(err));
    assert(!result.admitted);
    assert(!result.acknowledged);
    assert(!result.run_state_inserted);
    assert(result.error != SpecAdmissionError::NoError);
    result
}

pub exec fn checked_admission_decision_ok() -> (result: SpecAdmissionOutcome)
    ensures
        result.error == spec_outcome_error_ok(),
        result.admitted == spec_outcome_admitted_ok(),
        result.acknowledged == spec_outcome_acknowledged_ok(),
        result.run_state_inserted == spec_outcome_run_state_inserted_ok(),
        result.admitted,
        result.acknowledged,
        result.run_state_inserted,
        result.error == SpecAdmissionError::NoError,
{
    let result = admission_decision_ok();
    assert(result.error == spec_outcome_error_ok());
    assert(result.admitted == spec_outcome_admitted_ok());
    assert(result.acknowledged == spec_outcome_acknowledged_ok());
    assert(result.run_state_inserted == spec_outcome_run_state_inserted_ok());
    assert(result.admitted);
    assert(result.acknowledged);
    assert(result.run_state_inserted);
    assert(result.error == SpecAdmissionError::NoError);
    result
}

pub proof fn proof_artifact_not_found_rejects_before_ack()
    ensures
        spec_outcome_error(SpecArtifactEnvelopeError::ArtifactNotFound)
            == SpecAdmissionError::StrictAdmissionMissingArtifact,
        !spec_outcome_admitted(SpecArtifactEnvelopeError::ArtifactNotFound),
        !spec_outcome_acknowledged(SpecArtifactEnvelopeError::ArtifactNotFound),
        !spec_outcome_run_state_inserted(SpecArtifactEnvelopeError::ArtifactNotFound),
        spec_outcome_rejects(SpecArtifactEnvelopeError::ArtifactNotFound),
{
    reveal(spec_outcome_error);
    reveal(spec_outcome_admitted);
    reveal(spec_outcome_acknowledged);
    reveal(spec_outcome_run_state_inserted);
    reveal(spec_outcome_rejects);
}

pub proof fn proof_postcard_decode_failed_rejects_before_ack()
    ensures
        spec_outcome_error(SpecArtifactEnvelopeError::PostcardDecodeFailed)
            == SpecAdmissionError::MalformedAcceptedArtifact,
        !spec_outcome_admitted(SpecArtifactEnvelopeError::PostcardDecodeFailed),
        !spec_outcome_acknowledged(SpecArtifactEnvelopeError::PostcardDecodeFailed),
        !spec_outcome_run_state_inserted(SpecArtifactEnvelopeError::PostcardDecodeFailed),
        spec_outcome_rejects(SpecArtifactEnvelopeError::PostcardDecodeFailed),
{
    reveal(spec_outcome_error);
    reveal(spec_outcome_admitted);
    reveal(spec_outcome_acknowledged);
    reveal(spec_outcome_run_state_inserted);
    reveal(spec_outcome_rejects);
}

pub proof fn proof_artifact_evidence_invalid_rejects_before_ack()
    ensures
        spec_outcome_error(SpecArtifactEnvelopeError::ArtifactEvidenceInvalid)
            == SpecAdmissionError::InvalidVerificationProof,
        !spec_outcome_admitted(SpecArtifactEnvelopeError::ArtifactEvidenceInvalid),
        !spec_outcome_acknowledged(SpecArtifactEnvelopeError::ArtifactEvidenceInvalid),
        !spec_outcome_run_state_inserted(SpecArtifactEnvelopeError::ArtifactEvidenceInvalid),
        spec_outcome_rejects(SpecArtifactEnvelopeError::ArtifactEvidenceInvalid),
{
    reveal(spec_outcome_error);
    reveal(spec_outcome_admitted);
    reveal(spec_outcome_acknowledged);
    reveal(spec_outcome_run_state_inserted);
    reveal(spec_outcome_rejects);
}

pub proof fn proof_invalid_gate_count_rejects_before_ack()
    ensures
        spec_outcome_error(SpecArtifactEnvelopeError::InvalidGateCount)
            == SpecAdmissionError::InvalidVerificationProof,
        !spec_outcome_admitted(SpecArtifactEnvelopeError::InvalidGateCount),
        !spec_outcome_acknowledged(SpecArtifactEnvelopeError::InvalidGateCount),
        !spec_outcome_run_state_inserted(SpecArtifactEnvelopeError::InvalidGateCount),
        spec_outcome_rejects(SpecArtifactEnvelopeError::InvalidGateCount),
{
    reveal(spec_outcome_error);
    reveal(spec_outcome_admitted);
    reveal(spec_outcome_acknowledged);
    reveal(spec_outcome_run_state_inserted);
    reveal(spec_outcome_rejects);
}

pub proof fn proof_missing_proof_flag_bounded_rejects_before_ack()
    ensures
        spec_outcome_error(SpecArtifactEnvelopeError::MissingRequiredProofFlagBounded)
            == SpecAdmissionError::InvalidVerificationProof,
        !spec_outcome_admitted(SpecArtifactEnvelopeError::MissingRequiredProofFlagBounded),
        !spec_outcome_acknowledged(SpecArtifactEnvelopeError::MissingRequiredProofFlagBounded),
        !spec_outcome_run_state_inserted(
            SpecArtifactEnvelopeError::MissingRequiredProofFlagBounded,
        ),
        spec_outcome_rejects(SpecArtifactEnvelopeError::MissingRequiredProofFlagBounded),
{
    reveal(spec_outcome_error);
    reveal(spec_outcome_admitted);
    reveal(spec_outcome_acknowledged);
    reveal(spec_outcome_run_state_inserted);
    reveal(spec_outcome_rejects);
}

pub proof fn proof_missing_proof_flag_taint_safe_rejects_before_ack()
    ensures
        spec_outcome_error(SpecArtifactEnvelopeError::MissingRequiredProofFlagTaintSafe)
            == SpecAdmissionError::InvalidVerificationProof,
        !spec_outcome_admitted(SpecArtifactEnvelopeError::MissingRequiredProofFlagTaintSafe),
        !spec_outcome_acknowledged(SpecArtifactEnvelopeError::MissingRequiredProofFlagTaintSafe),
        !spec_outcome_run_state_inserted(
            SpecArtifactEnvelopeError::MissingRequiredProofFlagTaintSafe,
        ),
        spec_outcome_rejects(SpecArtifactEnvelopeError::MissingRequiredProofFlagTaintSafe),
{
    reveal(spec_outcome_error);
    reveal(spec_outcome_admitted);
    reveal(spec_outcome_acknowledged);
    reveal(spec_outcome_run_state_inserted);
    reveal(spec_outcome_rejects);
}

pub proof fn proof_missing_proof_flag_retry_safe_rejects_before_ack()
    ensures
        spec_outcome_error(SpecArtifactEnvelopeError::MissingRequiredProofFlagRetrySafe)
            == SpecAdmissionError::InvalidVerificationProof,
        !spec_outcome_admitted(SpecArtifactEnvelopeError::MissingRequiredProofFlagRetrySafe),
        !spec_outcome_acknowledged(SpecArtifactEnvelopeError::MissingRequiredProofFlagRetrySafe),
        !spec_outcome_run_state_inserted(
            SpecArtifactEnvelopeError::MissingRequiredProofFlagRetrySafe,
        ),
        spec_outcome_rejects(SpecArtifactEnvelopeError::MissingRequiredProofFlagRetrySafe),
{
    reveal(spec_outcome_error);
    reveal(spec_outcome_admitted);
    reveal(spec_outcome_acknowledged);
    reveal(spec_outcome_run_state_inserted);
    reveal(spec_outcome_rejects);
}

pub proof fn proof_missing_proof_flag_durable_rejects_before_ack()
    ensures
        spec_outcome_error(SpecArtifactEnvelopeError::MissingRequiredProofFlagDurable)
            == SpecAdmissionError::InvalidVerificationProof,
        !spec_outcome_admitted(SpecArtifactEnvelopeError::MissingRequiredProofFlagDurable),
        !spec_outcome_acknowledged(SpecArtifactEnvelopeError::MissingRequiredProofFlagDurable),
        !spec_outcome_run_state_inserted(
            SpecArtifactEnvelopeError::MissingRequiredProofFlagDurable,
        ),
        spec_outcome_rejects(SpecArtifactEnvelopeError::MissingRequiredProofFlagDurable),
{
    reveal(spec_outcome_error);
    reveal(spec_outcome_admitted);
    reveal(spec_outcome_acknowledged);
    reveal(spec_outcome_run_state_inserted);
    reveal(spec_outcome_rejects);
}

pub proof fn proof_missing_proof_flag_replayable_rejects_before_ack()
    ensures
        spec_outcome_error(SpecArtifactEnvelopeError::MissingRequiredProofFlagReplayable)
            == SpecAdmissionError::InvalidVerificationProof,
        !spec_outcome_admitted(SpecArtifactEnvelopeError::MissingRequiredProofFlagReplayable),
        !spec_outcome_acknowledged(SpecArtifactEnvelopeError::MissingRequiredProofFlagReplayable),
        !spec_outcome_run_state_inserted(
            SpecArtifactEnvelopeError::MissingRequiredProofFlagReplayable,
        ),
        spec_outcome_rejects(SpecArtifactEnvelopeError::MissingRequiredProofFlagReplayable),
{
    reveal(spec_outcome_error);
    reveal(spec_outcome_admitted);
    reveal(spec_outcome_acknowledged);
    reveal(spec_outcome_run_state_inserted);
    reveal(spec_outcome_rejects);
}

pub proof fn proof_missing_proof_flag_idempotency_verified_rejects_before_ack()
    ensures
        spec_outcome_error(SpecArtifactEnvelopeError::MissingRequiredProofFlagIdempotencyVerified)
            == SpecAdmissionError::InvalidVerificationProof,
        !spec_outcome_admitted(
            SpecArtifactEnvelopeError::MissingRequiredProofFlagIdempotencyVerified,
        ),
        !spec_outcome_acknowledged(
            SpecArtifactEnvelopeError::MissingRequiredProofFlagIdempotencyVerified,
        ),
        !spec_outcome_run_state_inserted(
            SpecArtifactEnvelopeError::MissingRequiredProofFlagIdempotencyVerified,
        ),
        spec_outcome_rejects(
            SpecArtifactEnvelopeError::MissingRequiredProofFlagIdempotencyVerified,
        ),
{
    reveal(spec_outcome_error);
    reveal(spec_outcome_admitted);
    reveal(spec_outcome_acknowledged);
    reveal(spec_outcome_run_state_inserted);
    reveal(spec_outcome_rejects);
}

pub proof fn proof_missing_idempotency_attestation_rejects_before_ack()
    ensures
        spec_outcome_error(SpecArtifactEnvelopeError::MissingIdempotencyAttestation)
            == SpecAdmissionError::InvalidVerificationProof,
        !spec_outcome_admitted(SpecArtifactEnvelopeError::MissingIdempotencyAttestation),
        !spec_outcome_acknowledged(SpecArtifactEnvelopeError::MissingIdempotencyAttestation),
        !spec_outcome_run_state_inserted(SpecArtifactEnvelopeError::MissingIdempotencyAttestation),
        spec_outcome_rejects(SpecArtifactEnvelopeError::MissingIdempotencyAttestation),
{
    reveal(spec_outcome_error);
    reveal(spec_outcome_admitted);
    reveal(spec_outcome_acknowledged);
    reveal(spec_outcome_run_state_inserted);
    reveal(spec_outcome_rejects);
}

pub proof fn proof_artifact_digest_mismatch_rejects_before_ack()
    ensures
        spec_outcome_error(SpecArtifactEnvelopeError::ArtifactDigestMismatch)
            == SpecAdmissionError::DigestMismatch,
        !spec_outcome_admitted(SpecArtifactEnvelopeError::ArtifactDigestMismatch),
        !spec_outcome_acknowledged(SpecArtifactEnvelopeError::ArtifactDigestMismatch),
        !spec_outcome_run_state_inserted(SpecArtifactEnvelopeError::ArtifactDigestMismatch),
        spec_outcome_rejects(SpecArtifactEnvelopeError::ArtifactDigestMismatch),
{
    reveal(spec_outcome_error);
    reveal(spec_outcome_admitted);
    reveal(spec_outcome_acknowledged);
    reveal(spec_outcome_run_state_inserted);
    reveal(spec_outcome_rejects);
}

pub proof fn proof_decision_total(err: SpecArtifactEnvelopeError)
    ensures
        !spec_outcome_admitted(err) || !spec_outcome_rejects(err),
{
    reveal(spec_outcome_admitted);
    reveal(spec_outcome_rejects);
    assert(!spec_outcome_admitted(err));
    assert(spec_outcome_rejects(err));
}

pub proof fn proof_rejection_before_ack_and_run_state(err: SpecArtifactEnvelopeError)
    requires
        spec_outcome_rejects(err),
    ensures
        !spec_outcome_admitted(err),
        !spec_outcome_acknowledged(err),
        !spec_outcome_run_state_inserted(err),
        spec_outcome_error(err) != SpecAdmissionError::NoError,
{
    reveal(spec_outcome_rejects);
    reveal(spec_outcome_admitted);
    reveal(spec_outcome_acknowledged);
    reveal(spec_outcome_run_state_inserted);
    reveal(spec_outcome_error);
    assert(spec_outcome_rejects(err));
    assert(!spec_outcome_admitted(err));
    assert(!spec_outcome_acknowledged(err));
    assert(!spec_outcome_run_state_inserted(err));
}

pub proof fn proof_success_implies_ack_and_run_state()
    ensures
        spec_outcome_admitted_ok(),
        spec_outcome_acknowledged_ok(),
        spec_outcome_run_state_inserted_ok(),
        spec_outcome_error_ok() == SpecAdmissionError::NoError,
{
    reveal(spec_outcome_admitted_ok);
    reveal(spec_outcome_acknowledged_ok);
    reveal(spec_outcome_run_state_inserted_ok);
    reveal(spec_outcome_error_ok);
}

}
fn main() {}
