//                                                 (crates/vb_storage/src/admission/proof.rs:63-78)
//                                                 (crates/vb_storage/src/admission/verification.rs:33-59)
//                                                 (crates/vb_storage/src/admission/verification.rs:61-108)
//                                                 (crates/vb_storage/src/admission/verification.rs:136-151)
//                                                 (crates/vb_runtime/src/admission/registered_verification.rs:15-22)
//                                                 (crates/vb_runtime/src/admission/registered_verification.rs:24-49)
//                                                 (crates/vb_runtime/src/admission/parts/chunk_001_types_errors_traits.rs:5-40)
// (crates/vb_storage/src/admission.rs:51-59 performs no gate-count
// submit_prepared_artifact at crates/vb_storage/src/admission.rs:61-78,
// DRIFT POLICY: This file MUST be regenerated whenever the production
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

// `crates/vb_runtime/src/admission/parts/chunk_001_types_errors_traits.rs:1`. The value `15` is
pub const REQUIRED_GATE_COUNT: u8 = 15;

// at `crates/vb_runtime/src/admission/parts/chunk_001_types_errors_traits.rs:5-40`,
// `crates/vb_runtime/src/admission/registered_verification.rs:15-22`),
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArtifactEnvelopeErrorKind {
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

// (crates/vb_storage/src/admission/proof.rs:63-78). `REQUIRED_GATE_COUNT`
pub const PREPARED_GATE_COUNT: u8 = 0;

// `crates/vb_storage/src/admission/proof.rs:63-78` forces gate_count 0,
// admission/proof.rs:82-98), and `prepare_with_profile` at
// `crates/vb_storage/src/admission/verification.rs:33-59` then sets
// `submit_artifact_with_contracts` (`crates/vb_storage/src/admission.rs:51-59`) performs no
// `crates/vb_storage/src/admission/verification.rs:61-108`, which
// at `crates/vb_runtime/src/admission/artifact_envelope_tests.rs:183-278`).
// `crates/vb_runtime/src/admission/parts/chunk_003_stores.rs:59-76`)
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
) -> Result<(), ArtifactEnvelopeErrorKind> {
    if gate_count != PREPARED_GATE_COUNT
        || !bounded_claimed
        || taint_safe_claimed
        || retry_safe_claimed
        || durable
        || replayable_claimed
        || !idempotency_verified_claimed
        || !artifact_digest_matches
        || !idempotency_attestation_absent
    {
        return Err(ArtifactEnvelopeErrorKind::ArtifactEvidenceInvalid);
    }
    Ok(())
}
