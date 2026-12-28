use crate::admission::{AcceptedArtifactStore, ArtifactEnvelopeError};
use crate::{RuntimeError, RuntimeResult};
use vb_core::{ActionContract, CompiledWorkflow, RuntimePolicy, WorkflowDigest};
use vb_storage::AcceptedArtifact;

pub(super) fn validate(
    store: &dyn AcceptedArtifactStore,
    policy: RuntimePolicy,
    artifact: WorkflowDigest,
    workflow: &CompiledWorkflow,
    contracts: &[ActionContract],
) -> RuntimeResult<()> {
    match policy {
        RuntimePolicy::Relaxed => return Ok(()),
        RuntimePolicy::Strict | RuntimePolicy::Journaled => {}
        _ => {
            return Err(RuntimeError::AdmissionArtifactInvalid {
                digest: workflow.digest(),
            });
        }
    }
    let digest = workflow.digest();
    let artifact = load_artifact(store, artifact, policy)?;
    crate::admission::verify_stored_artifact(store, &artifact, Some(policy))
        .map_err(|_| RuntimeError::AdmissionArtifactInvalid { digest })?;
    crate::admission::check_artifact_ir_version(&artifact)
        .map_err(|_| RuntimeError::AdmissionArtifactInvalid { digest })?;
    compare_execution_tuple(&artifact, workflow, contracts)
}

/// The artifact that every step of this admission judges.
pub(super) fn choose(
    store: &dyn AcceptedArtifactStore,
    policy: RuntimePolicy,
    workflow: &CompiledWorkflow,
    contracts: &[ActionContract],
) -> RuntimeResult<WorkflowDigest> {
    let digest = workflow.digest();
    match policy {
        RuntimePolicy::Strict | RuntimePolicy::Journaled => store
            .artifact_for_admission(digest, policy, contracts)
            .map_err(load_error(digest)),
        _ => Ok(digest),
    }
}

fn load_artifact(
    store: &dyn AcceptedArtifactStore,
    digest: WorkflowDigest,
    policy: RuntimePolicy,
) -> RuntimeResult<AcceptedArtifact> {
    store
        .load_artifact_for_admission(digest, policy)
        .map_err(load_error(digest))
}

fn load_error(digest: WorkflowDigest) -> impl FnOnce(ArtifactEnvelopeError) -> RuntimeError {
    move |error| match error {
        ArtifactEnvelopeError::ArtifactNotFound { digest } => {
            RuntimeError::AdmissionArtifactNotFound { digest }
        }
        ArtifactEnvelopeError::StoreUnreadable { source, .. } => source.into(),
        ArtifactEnvelopeError::ArtifactDigestMismatch { requested, found } => {
            RuntimeError::AdmissionArtifactDigestMismatch { requested, found }
        }
        _ => RuntimeError::AdmissionArtifactInvalid { digest },
    }
}

fn compare_execution_tuple(
    artifact: &AcceptedArtifact,
    workflow: &CompiledWorkflow,
    contracts: &[ActionContract],
) -> RuntimeResult<()> {
    let digest = workflow.digest();
    if artifact.source_digest != digest {
        return Err(RuntimeError::AdmissionArtifactDigestMismatch {
            requested: digest,
            found: artifact.source_digest,
        });
    }
    compare_action_abi_digests(artifact, contracts)?;
    let payload = postcard::to_allocvec(&workflow.to_parts())
        .map_err(|_| RuntimeError::AdmissionArtifactInvalid { digest })?;
    if payload != artifact.ir || contracts != artifact.action_contracts.as_ref() {
        return Err(RuntimeError::AdmissionArtifactInvalid { digest });
    }
    Ok(())
}

fn compare_action_abi_digests(
    artifact: &AcceptedArtifact,
    contracts: &[ActionContract],
) -> RuntimeResult<()> {
    for contract in contracts {
        let Some(accepted) = artifact
            .action_contracts
            .iter()
            .find(|accepted| accepted.id == contract.id)
        else {
            continue;
        };
        let expected = crate::recovery::action_contract_abi_digest(accepted)?;
        let submitted = crate::recovery::action_contract_abi_digest(contract)?;
        if submitted != expected {
            return Err(RuntimeError::AdmissionActionAbiDigestMismatch {
                action: contract.id,
                expected,
                submitted,
            });
        }
    }
    Ok(())
}
