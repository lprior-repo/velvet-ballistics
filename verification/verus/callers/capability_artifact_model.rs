const CALLS: [&str; 3] = ["decision::digests", "decision::certificate_is_current", "decision::grants_nothing_extra"];

#[path = "crates/vb_runtime/src/admission/parts/chunk_005_admit_core.rs"]
mod chunk_005_admit_core {
pub fn admit_run(
    store: &dyn AcceptedArtifactStore,
    policy: RuntimePolicy,
    digest: WorkflowDigest,
    run_id: RunId,
    caps: CapabilitySet,
) -> Result<RunAdmission, AdmissionError> {
    route_admission(store, policy, run_id, digest, caps, |artifact, caps| {
        let decision = verify_admission_artifact(store, &artifact, policy)?;
        if artifact.digest != digest && artifact.source_digest != digest {
            return Err(AdmissionError::ArtifactDigestMismatch {
                requested: digest,
                found: artifact.digest,
            });
        }
        Ok(RunAdmission::new(artifact.digest, run_id, caps, policy)
            .with_ir_compat_decision(decision))
    })
}

// Both admission paths must load a matching envelope before interpreting its
// contents. Only relaxed policy can issue a record without a stored artifact.
fn route_admission(
    store: &dyn AcceptedArtifactStore,
    policy: RuntimePolicy,
    run_id: RunId,
    digest: WorkflowDigest,
    caps: CapabilitySet,
    verify: impl FnOnce(
        vb_storage::AcceptedArtifact,
        CapabilitySet,
    ) -> Result<RunAdmission, AdmissionError>,
) -> Result<RunAdmission, AdmissionError> {
    match policy {
        RuntimePolicy::Strict | RuntimePolicy::Journaled => {
            let artifact = store
                .load_artifact_for_admission(digest, policy)
                .map_err(map_artifact_envelope_error)?;
            validate_envelope_digest(&artifact).map_err(map_artifact_envelope_error)?;
            verify(artifact, caps)
        }
        RuntimePolicy::Relaxed => Ok(RunAdmission::new(digest, run_id, caps, policy)),
        _ => Err(AdmissionError::ArtifactInvalidProofFlag {
            flag: "runtime_policy",
        }),
    }
}

pub fn admit_artifact_run(
    store: &dyn AcceptedArtifactStore,
    policy: RuntimePolicy,
    run_id: RunId,
    artifact_digest: WorkflowDigest,
    caps: CapabilitySet,
) -> Result<RunAdmission, AdmissionError> {
    admit_artifact_run_with_certificate_floor(
        store,
        policy,
        run_id,
        artifact_digest,
        caps,
        EventSeq::ZERO,
    )
}

pub fn admit_artifact_run_with_certificate_floor(
    store: &dyn AcceptedArtifactStore,
    policy: RuntimePolicy,
    run_id: RunId,
    artifact_digest: WorkflowDigest,
    caps: CapabilitySet,
    required_at_least: EventSeq,
) -> Result<RunAdmission, AdmissionError> {
    route_admission(
        store,
        policy,
        run_id,
        artifact_digest,
        caps,
        |artifact, caps| {
            let decision = verify_admission_artifact(store, &artifact, policy)?;
            verify_admission_digest(&artifact, artifact_digest)?;
            verify_certificate_floor(&artifact, artifact_digest, required_at_least)?;
            verify_admission_capabilities(&artifact, &caps)?;
            Ok(admission_from_artifact(
                artifact, run_id, caps, policy, decision,
            ))
        },
    )
}

fn verify_admission_artifact(
    store: &dyn AcceptedArtifactStore,
    artifact: &vb_storage::AcceptedArtifact,
    policy: RuntimePolicy,
) -> Result<CompatDecision, AdmissionError> {
    verify_stored_artifact(store, artifact, None).map_err(map_artifact_envelope_error)?;
    verify_stored_artifact(store, artifact, Some(policy)).map_err(|_| {
        AdmissionError::ArtifactInvalidProofFlag {
            flag: "admission_policy",
        }
    })?;
    check_artifact_ir_version(artifact)
}

fn verify_admission_digest(
    artifact: &vb_storage::admission::AcceptedArtifact,
    artifact_digest: WorkflowDigest,
) -> Result<(), AdmissionError> {
    let found = match decision::digests(
        artifact.digest == artifact_digest,
        artifact.source_digest == artifact_digest,
        artifact.verification.digest == artifact.digest,
    ) {
        decision::DigestVerdict::Match => return Ok(()),
        decision::DigestVerdict::OtherArtifact => artifact.digest,
        decision::DigestVerdict::OtherProof => artifact.verification.digest,
    };
    Err(AdmissionError::ArtifactDigestMismatch {
        requested: artifact_digest,
        found,
    })
}

fn verify_certificate_floor(
    artifact: &vb_storage::admission::AcceptedArtifact,
    artifact_digest: WorkflowDigest,
    required_at_least: EventSeq,
) -> Result<(), AdmissionError> {
    if !decision::certificate_is_current(artifact.accepted_at_seq.get(), required_at_least.get()) {
        return Err(AdmissionError::ArtifactCertificateStale {
            digest: artifact_digest,
            accepted_at_seq: artifact.accepted_at_seq,
            required_at_least,
        });
    }
    Ok(())
}

fn verify_admission_capabilities(
    artifact: &vb_storage::admission::AcceptedArtifact,
    caps: &CapabilitySet,
) -> Result<(), AdmissionError> {
    for required_cap in artifact.required_capabilities.iter() {
        check_capability(required_cap.action_id(), required_cap, caps)?;
    }
    let required_count = distinct_required_capability_count(&artifact.required_capabilities);
    let granted_count = caps.len();
    if !decision::grants_nothing_extra(required_count, granted_count) {
        return Err(AdmissionError::CapabilityCountMismatch {
            required_count,
            granted_count,
        });
    }
    Ok(())
}

fn distinct_required_capability_count(required: &[Capability]) -> usize {
    let mut count = 0usize;
    let mut remaining = required;
    while let Some((first, rest)) = remaining.split_first() {
        let duplicated_later = rest.iter().any(|candidate| {
            candidate.action_id() == first.action_id() && candidate.name() == first.name()
        });
        if !duplicated_later {
            count = count.saturating_add(1);
        }
        remaining = rest;
    }
    count
}

}

#[path = "crates/vb_runtime/src/admission/parts/chunk_004_validation.rs"]
mod chunk_004_validation {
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

}
