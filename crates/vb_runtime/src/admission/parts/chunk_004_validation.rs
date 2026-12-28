fn validate_accepted_artifact_envelope(
    store: &dyn AcceptedArtifactStore,
    artifact: &vb_storage::admission::AcceptedArtifact,
) -> Result<(), ArtifactEnvelopeError> {
    validate_envelope_digest(artifact)?;
    verify_stored_artifact(store, artifact, None).map(|_| ())
}

fn validate_envelope_digest(
    artifact: &vb_storage::admission::AcceptedArtifact,
) -> Result<(), ArtifactEnvelopeError> {
    if artifact.verification.digest != artifact.digest {
        return Err(ArtifactEnvelopeError::ArtifactDigestMismatch {
            requested: artifact.digest,
            found: artifact.verification.digest,
        });
    }
    Ok(())
}

pub(crate) fn check_artifact_ir_version(
    artifact: &vb_storage::admission::AcceptedArtifact,
) -> Result<vb_storage::compat::CompatDecision, AdmissionError> {
    let decision = vb_storage::compat::decide_boundary(
        vb_storage::compat::artifact_ir_version_inputs(artifact.artifact_version),
        vb_storage::compat::schema_version_digest(artifact.artifact_version),
        vb_storage::compat::schema_version_digest(vb_storage::compat::CURRENT_IR_VERSION),
    );
    if permits_live_ir(&decision) {
        Ok(decision)
    } else {
        Err(AdmissionError::ArtifactVersionIncompatible {
            held: artifact.artifact_version,
            required: vb_storage::compat::CURRENT_IR_VERSION,
            code: decision.decision_code.code(),
        })
    }
}

pub(crate) fn permits_live_ir(decision: &vb_storage::compat::CompatDecision) -> bool {
    decision.authorize_live_effect().is_ok()
}

fn map_artifact_envelope_error(source: ArtifactEnvelopeError) -> AdmissionError {
    match source {
        ArtifactEnvelopeError::ArtifactNotFound { digest }
        | ArtifactEnvelopeError::StoreUnreadable { digest, .. } => {
            AdmissionError::ArtifactNotFound { digest }
        }
        ArtifactEnvelopeError::PostcardDecodeFailed => AdmissionError::ArtifactEnvelopeDecodeFailed,
        ArtifactEnvelopeError::ArtifactEvidenceInvalid
        | ArtifactEnvelopeError::PlanRefused { .. }
        | ArtifactEnvelopeError::MissingRequiredProofFlagBounded
        | ArtifactEnvelopeError::MissingRequiredProofFlagTaintSafe
        | ArtifactEnvelopeError::MissingRequiredProofFlagRetrySafe
        | ArtifactEnvelopeError::MissingRequiredProofFlagDurable
        | ArtifactEnvelopeError::MissingRequiredProofFlagReplayable
        | ArtifactEnvelopeError::MissingRequiredProofFlagIdempotencyVerified
        | ArtifactEnvelopeError::MissingIdempotencyAttestation { .. } => {
            map_artifact_proof_error(source)
        }
        ArtifactEnvelopeError::InvalidGateCount { found, required } => {
            AdmissionError::ArtifactInvalidGateCount { found, required }
        }
        ArtifactEnvelopeError::ArtifactDigestMismatch { requested, found } => {
            AdmissionError::ArtifactDigestMismatch { requested, found }
        }
    }
}

pub(crate) static EVIDENCE_LABEL: &str = "evidence";

fn map_artifact_proof_error(source: ArtifactEnvelopeError) -> AdmissionError {
    let flag = match source {
        ArtifactEnvelopeError::ArtifactEvidenceInvalid => EVIDENCE_LABEL,
        ArtifactEnvelopeError::PlanRefused { .. } => "plan",
        ArtifactEnvelopeError::MissingRequiredProofFlagBounded => "bounded",
        ArtifactEnvelopeError::MissingRequiredProofFlagTaintSafe => "taint_safe",
        ArtifactEnvelopeError::MissingRequiredProofFlagRetrySafe => "retry_safe",
        ArtifactEnvelopeError::MissingRequiredProofFlagDurable => "durable",
        ArtifactEnvelopeError::MissingRequiredProofFlagReplayable => "replayable",
        ArtifactEnvelopeError::MissingRequiredProofFlagIdempotencyVerified => {
            "idempotency_verified"
        }
        ArtifactEnvelopeError::MissingIdempotencyAttestation { .. } => "idempotency_attested",
        _ => "evidence",
    };
    AdmissionError::ArtifactInvalidProofFlag { flag }
}
