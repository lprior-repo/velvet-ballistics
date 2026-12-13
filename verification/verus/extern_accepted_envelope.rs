// `REQUIRED_GATE_COUNT` at crates/vb_runtime/src/admission/parts/chunk_001_types_errors_traits.rs:1
// `submit_artifact_with_contracts` (crates/vb_storage/src/admission.rs:51-59)
// `submit_prepared_artifact` check, issuance, readback (crates/vb_storage/src/admission.rs:61-78)
#![forbid(unsafe_code)]
#![allow(dead_code)]

use vstd::prelude::*;

verus! {

#[verifier::external]
#[path = "production_inner/accepted_envelope_production.rs"]
pub mod prod;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpecArtifactEnvelopeError {
    ArtifactNotFound,
    PostcardDecodeFailed,
    ArtifactEvidenceInvalid,
    InvalidGateCount,
    MissingRequiredProofFlagBounded,
    MissingRequiredProofFlagTaintSafe,
    MissingRequiredProofFlagRetrySafe,
    MissingRequiredProofFlagDurable,
    MissingRequiredProofFlagReplayable,
    MissingRequiredProofFlagIdempotencyVerified,
    MissingIdempotencyAttestation,
    ArtifactDigestMismatch,
}

#[verifier::external]
fn convert_artifact_envelope_error(
    e: prod::ArtifactEnvelopeErrorKind,
) -> SpecArtifactEnvelopeError {
    match e {
        prod::ArtifactEnvelopeErrorKind::ArtifactNotFound => SpecArtifactEnvelopeError::ArtifactNotFound,
        prod::ArtifactEnvelopeErrorKind::PostcardDecodeFailed => SpecArtifactEnvelopeError::PostcardDecodeFailed,
        prod::ArtifactEnvelopeErrorKind::ArtifactEvidenceInvalid => SpecArtifactEnvelopeError::ArtifactEvidenceInvalid,
        prod::ArtifactEnvelopeErrorKind::InvalidGateCount => SpecArtifactEnvelopeError::InvalidGateCount,
        prod::ArtifactEnvelopeErrorKind::MissingRequiredProofFlagBounded => SpecArtifactEnvelopeError::MissingRequiredProofFlagBounded,
        prod::ArtifactEnvelopeErrorKind::MissingRequiredProofFlagTaintSafe => SpecArtifactEnvelopeError::MissingRequiredProofFlagTaintSafe,
        prod::ArtifactEnvelopeErrorKind::MissingRequiredProofFlagRetrySafe => SpecArtifactEnvelopeError::MissingRequiredProofFlagRetrySafe,
        prod::ArtifactEnvelopeErrorKind::MissingRequiredProofFlagDurable => SpecArtifactEnvelopeError::MissingRequiredProofFlagDurable,
        prod::ArtifactEnvelopeErrorKind::MissingRequiredProofFlagReplayable => SpecArtifactEnvelopeError::MissingRequiredProofFlagReplayable,
        prod::ArtifactEnvelopeErrorKind::MissingRequiredProofFlagIdempotencyVerified => SpecArtifactEnvelopeError::MissingRequiredProofFlagIdempotencyVerified,
        prod::ArtifactEnvelopeErrorKind::MissingIdempotencyAttestation => SpecArtifactEnvelopeError::MissingIdempotencyAttestation,
        prod::ArtifactEnvelopeErrorKind::ArtifactDigestMismatch => SpecArtifactEnvelopeError::ArtifactDigestMismatch,
    }
}

#[verifier::external]
pub fn proof_matches_prepared_shape(
    gate_count: u8,
    bounded_claimed: bool,
    taint_safe_claimed: bool,
    retry_safe_claimed: bool,
    durable: bool,
    replayable_claimed: bool,
    idempotency_verified_claimed: bool,
    artifact_digest_matches: bool,
    idempotency_attestation_absent: bool,
) -> Result<(), SpecArtifactEnvelopeError> {
    prod::proof_matches_prepared_shape(
        gate_count,
        bounded_claimed,
        taint_safe_claimed,
        retry_safe_claimed,
        durable,
        replayable_claimed,
        idempotency_verified_claimed,
        artifact_digest_matches,
        idempotency_attestation_absent,
    ).map_err(convert_artifact_envelope_error)
}

}
