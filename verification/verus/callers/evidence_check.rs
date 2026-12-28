const CALLS: [&str; 3] = ["evidence_check::bindings", "evidence_check::checksum", "evidence_check::supported"];

#[path = "crates/vb_storage/src/admission/verification.rs"]
mod pin_verification {
pub(crate) fn prepare_with_profile(
    workflow: &CompiledWorkflow,
    policy: RuntimePolicy,
    contracts: &[ActionContract],
    profile: ExecutorProfile<'_>,
) -> Result<AcceptedArtifact, JournalError> {
    let parts = checked_parts(workflow, policy, contracts, &profile)?;
    let ir = postcard::to_allocvec(&parts).map_err(JournalError::PostcardEncodeFailed)?;
    let evidence = build_evidence(&parts, &ir, policy, contracts)?;
    let mut proof = VerificationProof::new(zero_workflow_digest(), 0, false);
    proof.bounded_claimed = true;
    proof.idempotency_verified_claimed = true;
    proof.evidence = profile.wrap(evidence);
    let mut artifact = AcceptedArtifact {
        digest: zero_workflow_digest(),
        source_digest: workflow.digest(),
        policy_digest: compute_policy_digest(workflow)?,
        ir,
        verification: proof,
        accepted_at_seq: EventSeq::new(0),
        required_capabilities: required_capabilities_from_contracts(contracts)?,
        action_contracts: contracts.to_vec().into_boxed_slice(),
        artifact_version: crate::compat::CURRENT_IR_VERSION,
    };
    bind_artifact_digest(&mut artifact)?;
    Ok(artifact)
}

pub fn verify_accepted_artifact(
    artifact: &AcceptedArtifact,
) -> Result<CompiledWorkflow, JournalError> {
    let len = u32::try_from(artifact.ir.len()).map_err(|_| JournalError::ArtifactMalformed)?;
    if len > crate::constants::MAX_COMPILED_IR_BYTES {
        return Err(JournalError::PayloadTooLarge {
            len,
            max: crate::constants::MAX_COMPILED_IR_BYTES,
        });
    }
    let evidence = checked_evidence_schema(&artifact.verification.evidence)?;
    if !evidence_check::checksum(
        accepted_artifact_digest(artifact)? == artifact.digest,
        artifact.verification.digest == artifact.digest,
    ) {
        return Err(JournalError::ArtifactChecksumMismatch);
    }
    let (parts, trailing) = postcard::take_from_bytes::<WorkflowParts>(&artifact.ir)
        .map_err(JournalError::PostcardDecodeFailed)?;
    if !trailing.is_empty() {
        return Err(JournalError::ArtifactMalformed);
    }
    let profile = if parts.nodes.iter().any(|node| {
        matches!(
            node.kind,
            CompiledNodeKind::ForEachConcurrentStart { .. }
                | CompiledNodeKind::TogetherConcurrentStart { .. }
                | CompiledNodeKind::FirstSuccessStart { .. }
                | CompiledNodeKind::ConcurrentLaneEnd { .. }
                | CompiledNodeKind::ConcurrentGroupJoin { .. }
        )
    }) {
        WorkflowIrProfile::ConcurrentV3
    } else {
        WorkflowIrProfile::LegacyV2
    };
    let workflow = match profile {
        WorkflowIrProfile::LegacyV2 => CompiledWorkflow::try_from_parts(parts),
        WorkflowIrProfile::ConcurrentV3 => CompiledWorkflow::try_from_concurrent_parts(parts),
    }
    .map_err(JournalError::WorkflowReconstruction)?;
    let expected = prepare_compiled_artifact(
        &workflow,
        evidence.admission_policy,
        &artifact.action_contracts,
    )?;
    verify_expected_bindings(artifact, &expected)?;
    Ok(workflow)
}

pub fn verify_accepted_artifact_for_policy(
    artifact: &AcceptedArtifact,
    policy: RuntimePolicy,
) -> Result<CompiledWorkflow, JournalError> {
    let evidence = checked_evidence_schema(&artifact.verification.evidence)?;
    if evidence.admission_policy != policy {
        return Err(JournalError::ArtifactMalformed);
    }
    verify_accepted_artifact(artifact)
}

fn checked_evidence_schema(
    evidence: &ArtifactEvidence,
) -> Result<&ArtifactVerificationEvidence, JournalError> {
    match evidence {
        ArtifactEvidence::Packed(_) => Err(JournalError::ArtifactMalformed),
        ArtifactEvidence::Unverified => Err(classify_evidence_held(1)),
        ArtifactEvidence::Verified(evidence) if evidence.schema_version == EVIDENCE_VERSION => {
            Ok(evidence)
        }
        ArtifactEvidence::Verified(evidence) => {
            Err(classify_evidence_held(evidence.schema_version))
        }
    }
}

pub(crate) fn verify_expected_bindings(
    actual: &AcceptedArtifact,
    expected: &AcceptedArtifact,
) -> Result<(), JournalError> {
    let proof = historical_schema3::expected_proof(actual, expected)?;
    if !evidence_check::bindings(
        actual.source_digest == expected.source_digest,
        actual.policy_digest == expected.policy_digest,
        actual.ir == expected.ir,
        actual.verification == proof,
        actual.required_capabilities == expected.required_capabilities,
    ) {
        return Err(JournalError::ArtifactMalformed);
    }
    Ok(())
}

fn checked_parts(
    workflow: &CompiledWorkflow,
    policy: RuntimePolicy,
    contracts: &[ActionContract],
    profile: &ExecutorProfile<'_>,
) -> Result<WorkflowParts, JournalError> {
    if !evidence_check::supported(
        matches!(policy, RuntimePolicy::Relaxed),
        matches!(policy, RuntimePolicy::Journaled),
        matches!(policy, RuntimePolicy::Strict),
    ) {
        return Err(JournalError::ArtifactMalformed);
    }
    let mut parts = workflow.to_parts();
    let checked = match workflow.ir_profile() {
        WorkflowIrProfile::LegacyV2 => CompiledWorkflow::try_from_parts(parts.clone()),
        WorkflowIrProfile::ConcurrentV3 => {
            CompiledWorkflow::try_from_concurrent_parts(parts.clone())
        }
    };
    checked.map_err(JournalError::WorkflowReconstruction)?;
    vb_validate::shared::validate_with_contracts(&parts, contracts)
        .map_err(JournalError::ArtifactValidation)?;
    vb_core::action::validate_action_registry(contracts)
        .map_err(JournalError::ArtifactActionRegistry)?;
    validate_idempotency_contracts(contracts)?;
    profile.check(policy, contracts)?;
    parts.digest = zero_workflow_digest();
    let canonical = postcard::to_allocvec(&parts).map_err(JournalError::PostcardEncodeFailed)?;
    if digest(&canonical) != workflow.digest() {
        return Err(JournalError::ArtifactChecksumMismatch);
    }
    parts.digest = workflow.digest();
    Ok(parts)
}
}
