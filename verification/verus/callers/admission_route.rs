const CALLS: [&str; 1] = ["admission_route::required"];

#[path = "crates/vb_runtime/src/admission.rs"]
mod pin_admission {
fn requires_artifact(policy: RuntimePolicy) -> Result<bool, AdmissionError> {
    admission_route::required(
        matches!(policy, RuntimePolicy::Strict | RuntimePolicy::Journaled),
        matches!(policy, RuntimePolicy::Relaxed),
    )
    .ok_or(AdmissionError::ArtifactInvalidProofFlag {
        flag: "runtime_policy",
    })
}

pub fn admit_run_with_budget_policy(
    store: &dyn ArtifactStore,
    policy: RuntimePolicy,
    digest: WorkflowDigest,
    run_id: RunId,
    caps: CapabilitySet,
    budget: AdmissionBudgetRequest,
) -> Result<RunAdmission, AdmissionError> {
    validate_requested_budget(&budget)?;
    if requires_artifact(policy)? && !store.compiled_ir_exists(digest) {
        return Err(AdmissionError::ArtifactNotFound { digest });
    }
    Ok(RunAdmission::with_budget(
        digest,
        run_id,
        caps,
        policy,
        budget.requested,
    ))
}

fn validate_requested_budget(budget: &AdmissionBudgetRequest) -> Result<(), AdmissionError> {
    if budget.requested.max_run_time_seconds == 0 {
        return Err(AdmissionError::ResourceBudgetInvalidCapacity {
            resource: "max_run_time_seconds",
        });
    }
    validate_aggregate_budget(&budget.requested, &budget.policy).map_err(map_budget_error)?;
    let requested_usage = AggregateResourceUsage::default()
        .try_add_budget(&budget.requested)
        .map_err(map_budget_error)?;
    requested_usage
        .check_policy(&budget.policy)
        .map_err(map_budget_error)?;
    requested_usage
        .fits_within(&budget.available)
        .map_err(map_budget_error)
}

pub fn check_capability(
    action: ActionId,
    required: &Capability,
    granted: &CapabilitySet,
) -> Result<(), AdmissionError> {
    if granted.grants(required) {
        Ok(())
    } else {
        Err(AdmissionError::CapabilityDenied {
            action,
            required: required.clone(),
            granted: granted.clone(),
        })
    }
}
}

#[path = "crates/vb_runtime/src/admission/parts/chunk_005_admit_core.rs"]
mod pin_chunk_005_admit_core {
pub fn admit_run(
    store: &dyn AcceptedArtifactStore,
    policy: RuntimePolicy,
    digest: WorkflowDigest,
    run_id: RunId,
    caps: CapabilitySet,
) -> Result<RunAdmission, AdmissionError> {
    let (admitted_digest, decision) = if requires_artifact(policy)? {
        admit_run_artifact(store, policy, digest)?
    } else {
        (digest, None)
    };
    let mut admission = RunAdmission::new(admitted_digest, run_id, caps, policy);
    if let Some(decision) = decision {
        admission = admission.with_ir_compat_decision(decision);
    }
    Ok(admission)
}

fn admit_run_artifact(
    store: &dyn AcceptedArtifactStore,
    policy: RuntimePolicy,
    digest: WorkflowDigest,
) -> Result<(WorkflowDigest, Option<vb_storage::compat::CompatDecision>), AdmissionError> {
    let (artifact, decision) = load_admission_artifact(store, digest, policy)?;
    if !matches!(
        decision::digests(
            artifact.digest == digest,
            artifact.source_digest == digest,
            artifact.verification.digest == artifact.digest
        ),
        decision::DigestVerdict::Match
    ) {
        return Err(AdmissionError::ArtifactDigestMismatch {
            requested: digest,
            found: artifact.digest,
        });
    }
    Ok((artifact.digest, Some(decision)))
}

fn load_admission_artifact(
    store: &dyn AcceptedArtifactStore,
    artifact_digest: WorkflowDigest,
    policy: RuntimePolicy,
) -> Result<
    (
        vb_storage::admission::AcceptedArtifact,
        vb_storage::compat::CompatDecision,
    ),
    AdmissionError,
> {
    let artifact = store
        .load_artifact_for_admission(artifact_digest, policy)
        .map_err(map_artifact_envelope_error)?;
    validate_accepted_artifact_envelope(store, &artifact).map_err(map_artifact_envelope_error)?;
    verify_stored_artifact(store, &artifact, Some(policy)).map_err(|_| {
        AdmissionError::ArtifactInvalidProofFlag {
            flag: "admission_policy",
        }
    })?;
    let decision = check_artifact_ir_version(&artifact)?;
    Ok((artifact, decision))
}

pub fn admit_artifact_run_with_certificate_floor(
    store: &dyn AcceptedArtifactStore,
    policy: RuntimePolicy,
    run_id: RunId,
    artifact_digest: WorkflowDigest,
    caps: CapabilitySet,
    required_at_least: EventSeq,
) -> Result<RunAdmission, AdmissionError> {
    if requires_artifact(policy)? {
        admit_strict_artifact_run(
            store,
            run_id,
            artifact_digest,
            caps,
            policy,
            required_at_least,
        )
    } else {
        Ok(RunAdmission::new(artifact_digest, run_id, caps, policy))
    }
}
}

#[path = "crates/vb_runtime/src/admission/parts/chunk_004_validation.rs"]
mod pin_chunk_004_validation {
fn validate_accepted_artifact_envelope(
    store: &dyn AcceptedArtifactStore,
    artifact: &vb_storage::admission::AcceptedArtifact,
) -> Result<(), ArtifactEnvelopeError> {
    if artifact.verification.digest != artifact.digest {
        return Err(ArtifactEnvelopeError::ArtifactDigestMismatch {
            requested: artifact.digest,
            found: artifact.verification.digest,
        });
    }
    verify_stored_artifact(store, artifact, None).map(|_| ())
}

pub(crate) fn check_artifact_ir_version(
    artifact: &vb_storage::admission::AcceptedArtifact,
) -> Result<vb_storage::compat::CompatDecision, AdmissionError> {
    let decision = vb_storage::compat::decide_boundary(
        vb_storage::compat::artifact_ir_version_inputs(artifact.artifact_version),
        vb_storage::compat::schema_version_digest(artifact.artifact_version),
        vb_storage::compat::schema_version_digest(vb_storage::compat::CURRENT_IR_VERSION),
    );
    if decision.authorize_live_effect().is_ok() {
        Ok(decision)
    } else {
        Err(AdmissionError::ArtifactVersionIncompatible {
            held: artifact.artifact_version,
            required: vb_storage::compat::CURRENT_IR_VERSION,
            code: decision.decision_code.code(),
        })
    }
}
}

#[path = "crates/vb_runtime/src/admission/registered_verification.rs"]
mod pin_registered_verification {
pub(crate) fn verify_stored_artifact_detailed(
    store: &dyn AcceptedArtifactStore,
    artifact: &AcceptedArtifact,
    policy: Option<RuntimePolicy>,
) -> Result<CompiledWorkflow, StoredArtifactVerificationError> {
    if let vb_core::artifact::ArtifactEvidence::Packed(packed) = &artifact.verification.evidence {
        let catalog = store
            .executor_catalog()
            .ok_or(StoredArtifactVerificationError::Envelope(
                ArtifactEnvelopeError::ArtifactEvidenceInvalid,
            ))?;
        return catalog
            .verify_artifact(
                artifact,
                policy.map_or(packed.base.admission_policy, |policy| policy),
            )
            .map_err(Into::into);
    }
    match policy {
        Some(policy) => {
            vb_storage::admission::verify_accepted_artifact_for_policy(artifact, policy)
        }
        None => vb_storage::admission::verify_accepted_artifact(artifact),
    }
    .map_err(Into::into)
}
}
