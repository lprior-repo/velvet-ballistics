//   - `vb_runtime::admission::ArtifactEnvelopeError` (crates/vb_runtime/src/admission/parts/chunk_001_types_errors_traits.rs:5-40)
//   - `vb_runtime::admission::map_artifact_envelope_error` (crates/vb_runtime/src/admission/parts/chunk_004_validation.rs:33-56)
//     (crates/vb_runtime/src/admission/parts/chunk_005_admit_core.rs:67-89)
// DRIFT POLICY: `crates/vb_runtime/src/admission/parts/chunk_001_types_errors_traits.rs:5-40`,
// `crates/vb_runtime/src/admission/parts/chunk_004_validation.rs:33-56`,
// `crates/vb_runtime/src/admission/parts/chunk_005_admit_core.rs:67-89`
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

#[derive(Clone, Copy)]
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

#[derive(Clone, Copy)]
pub enum SpecAdmissionError {
    NoError,
    StrictAdmissionMissingArtifact,
    MalformedAcceptedArtifact,
    InvalidVerificationProof,
    DigestMismatch,
}

#[derive(Clone, Copy)]
pub struct SpecAdmissionOutcome {
    pub error: SpecAdmissionError,
    pub admitted: bool,
    pub acknowledged: bool,
    pub run_state_inserted: bool,
}

#[verifier::external]
pub fn admission_decision(err: SpecArtifactEnvelopeError) -> SpecAdmissionOutcome {
    SpecAdmissionOutcome {
        error: map_to_spec_error(err),
        admitted: false,
        acknowledged: false,
        run_state_inserted: false,
    }
}

#[verifier::external]
pub fn admission_decision_ok() -> SpecAdmissionOutcome {
    SpecAdmissionOutcome {
        error: SpecAdmissionError::NoError,
        admitted: true,
        acknowledged: true,
        run_state_inserted: true,
    }
}

// (crates/vb_runtime/src/admission/parts/chunk_004_validation.rs:33-56) into the 5-class
// `verification/verus/accepted_artifact_admission_decision.rs:18-53`.
#[verifier::external]
fn map_to_spec_error(err: SpecArtifactEnvelopeError) -> SpecAdmissionError {
    match err {
        SpecArtifactEnvelopeError::ArtifactNotFound => {
            SpecAdmissionError::StrictAdmissionMissingArtifact
        }
        SpecArtifactEnvelopeError::PostcardDecodeFailed => {
            SpecAdmissionError::MalformedAcceptedArtifact
        }
        SpecArtifactEnvelopeError::ArtifactEvidenceInvalid => {
            SpecAdmissionError::InvalidVerificationProof
        }
        SpecArtifactEnvelopeError::InvalidGateCount => SpecAdmissionError::InvalidVerificationProof,
        SpecArtifactEnvelopeError::MissingRequiredProofFlagBounded => {
            SpecAdmissionError::InvalidVerificationProof
        }
        SpecArtifactEnvelopeError::MissingRequiredProofFlagTaintSafe => {
            SpecAdmissionError::InvalidVerificationProof
        }
        SpecArtifactEnvelopeError::MissingRequiredProofFlagRetrySafe => {
            SpecAdmissionError::InvalidVerificationProof
        }
        SpecArtifactEnvelopeError::MissingRequiredProofFlagDurable => {
            SpecAdmissionError::InvalidVerificationProof
        }
        SpecArtifactEnvelopeError::MissingRequiredProofFlagReplayable => {
            SpecAdmissionError::InvalidVerificationProof
        }
        SpecArtifactEnvelopeError::MissingRequiredProofFlagIdempotencyVerified => {
            SpecAdmissionError::InvalidVerificationProof
        }
        SpecArtifactEnvelopeError::MissingIdempotencyAttestation => {
            SpecAdmissionError::InvalidVerificationProof
        }
        SpecArtifactEnvelopeError::ArtifactDigestMismatch => SpecAdmissionError::DigestMismatch,
    }
}
