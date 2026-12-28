use super::{AcceptedArtifactStore, ArtifactEnvelopeError};
use vb_core::{CompiledWorkflow, RuntimePolicy};
use vb_storage::AcceptedArtifact;

#[derive(Debug, thiserror::Error)]
pub(crate) enum StoredArtifactVerificationError {
    #[error(transparent)]
    Storage(#[from] vb_storage::JournalError),
    #[error(transparent)]
    Executor(#[from] vb_storage::executor::ExecutorError),
    #[error(transparent)]
    Envelope(#[from] ArtifactEnvelopeError),
}

pub(crate) fn verify_stored_artifact(
    store: &dyn AcceptedArtifactStore,
    artifact: &AcceptedArtifact,
    policy: Option<RuntimePolicy>,
) -> Result<CompiledWorkflow, ArtifactEnvelopeError> {
    require_registered_evidence(artifact)?;
    verify_stored_artifact_detailed(store, artifact, policy).map_err(envelope_error)
}

// A historical collection of boolean flags cannot substitute for evidence.
// Keep detailed verification unchanged for callers needing storage diagnostics.
pub(crate) fn require_registered_evidence(
    artifact: &AcceptedArtifact,
) -> Result<(), ArtifactEnvelopeError> {
    if matches!(
        artifact.verification.evidence,
        vb_core::artifact::ArtifactEvidence::Unverified
    ) {
        return Err(ArtifactEnvelopeError::ArtifactEvidenceInvalid);
    }
    Ok(())
}

fn envelope_error(error: StoredArtifactVerificationError) -> ArtifactEnvelopeError {
    use StoredArtifactVerificationError as E;
    use vb_storage::{JournalError, executor::ExecutorError};
    match error {
        E::Storage(JournalError::WorkflowReconstruction(rule))
        | E::Executor(ExecutorError::Artifact(JournalError::WorkflowReconstruction(rule))) => {
            ArtifactEnvelopeError::PlanRefused {
                rule: Box::new(rule),
            }
        }
        _ => ArtifactEnvelopeError::ArtifactEvidenceInvalid,
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::admission::MissingAcceptedArtifactStore;
    use std::sync::Arc;
    use vb_core::ActionId;
    use vb_core::Capability;
    use vb_core::action::{ActionName, Idempotency, RetrySafety, SideEffect};
    use vb_core::action_pack::PackedArtifactEvidence;
    use vb_core::artifact::ArtifactEvidence;

    fn artifact() -> Result<AcceptedArtifact, String> {
        crate::admission::tests::evidence_test_support::accepted_artifact_with_caps(Box::new([]))
    }

    #[test]
    fn malformed_ir_preserves_decoder_error_only_for_recovery()
    -> proptest::test_runner::TestCaseResult {
        let mut artifact = artifact().map_err(proptest::test_runner::TestCaseError::fail)?;
        artifact.ir.clear();
        artifact.digest = vb_storage::admission::accepted_artifact_digest(&artifact)?;
        artifact.verification.digest = artifact.digest;
        let store = MissingAcceptedArtifactStore;
        let detailed =
            verify_stored_artifact_detailed(&store, &artifact, Some(RuntimePolicy::Strict));
        proptest::prop_assert_eq!(
            detailed.as_ref().err().map(|error| error.to_string()),
            Some(
                vb_storage::JournalError::PostcardDecodeFailed(
                    postcard::Error::DeserializeUnexpectedEnd,
                )
                .to_string()
            )
        );
        proptest::prop_assert!(matches!(
            detailed,
            Err(StoredArtifactVerificationError::Storage(
                vb_storage::JournalError::PostcardDecodeFailed(
                    postcard::Error::DeserializeUnexpectedEnd
                )
            ))
        ));
        proptest::prop_assert_eq!(
            verify_stored_artifact(&store, &artifact, Some(RuntimePolicy::Strict)).map(|_| ()),
            Err(ArtifactEnvelopeError::ArtifactEvidenceInvalid)
        );
        Ok(())
    }

    #[test]
    fn checksum_failure_keeps_storage_cause_and_public_classification()
    -> proptest::test_runner::TestCaseResult {
        let mut artifact = artifact().map_err(proptest::test_runner::TestCaseError::fail)?;
        artifact.ir.push(0);
        let store = MissingAcceptedArtifactStore;
        proptest::prop_assert!(matches!(
            verify_stored_artifact_detailed(&store, &artifact, Some(RuntimePolicy::Strict)),
            Err(StoredArtifactVerificationError::Storage(
                vb_storage::JournalError::ArtifactChecksumMismatch
            ))
        ));
        proptest::prop_assert_eq!(
            verify_stored_artifact(&store, &artifact, Some(RuntimePolicy::Strict)).map(|_| ()),
            Err(ArtifactEnvelopeError::ArtifactEvidenceInvalid)
        );
        Ok(())
    }

    #[test]
    fn policy_failure_keeps_storage_cause_and_public_classification()
    -> proptest::test_runner::TestCaseResult {
        let artifact = artifact().map_err(proptest::test_runner::TestCaseError::fail)?;
        let store = MissingAcceptedArtifactStore;
        proptest::prop_assert!(matches!(
            verify_stored_artifact_detailed(&store, &artifact, Some(RuntimePolicy::Journaled)),
            Err(StoredArtifactVerificationError::Storage(
                vb_storage::JournalError::ArtifactMalformed
            ))
        ));
        proptest::prop_assert_eq!(
            verify_stored_artifact(&store, &artifact, Some(RuntimePolicy::Journaled)).map(|_| ()),
            Err(ArtifactEnvelopeError::ArtifactEvidenceInvalid)
        );
        Ok(())
    }

    #[test]
    fn packed_evidence_without_catalog_remains_rejected() -> proptest::test_runner::TestCaseResult {
        let mut artifact = artifact().map_err(proptest::test_runner::TestCaseError::fail)?;
        let ArtifactEvidence::Verified(base) = artifact.verification.evidence.clone() else {
            return Err(proptest::test_runner::TestCaseError::fail(String::from(
                "expected verified fixture evidence",
            )));
        };
        artifact.verification.evidence =
            ArtifactEvidence::Packed(Box::new(PackedArtifactEvidence {
                base: *base,
                packs: Box::new([]),
            }));
        let store = MissingAcceptedArtifactStore;
        proptest::prop_assert!(matches!(
            verify_stored_artifact_detailed(&store, &artifact, Some(RuntimePolicy::Strict)),
            Err(StoredArtifactVerificationError::Envelope(
                ArtifactEnvelopeError::ArtifactEvidenceInvalid
            ))
        ));
        proptest::prop_assert_eq!(
            verify_stored_artifact(&store, &artifact, Some(RuntimePolicy::Strict)).map(|_| ()),
            Err(ArtifactEnvelopeError::ArtifactEvidenceInvalid)
        );
        Ok(())
    }

    #[test]
    fn missing_catalog_recovery_string_uses_established_text()
    -> proptest::test_runner::TestCaseResult {
        let mut artifact = artifact().map_err(proptest::test_runner::TestCaseError::fail)?;
        let ArtifactEvidence::Verified(base) = artifact.verification.evidence.clone() else {
            return Err(proptest::test_runner::TestCaseError::fail(String::from(
                "expected verified fixture evidence",
            )));
        };
        artifact.verification.evidence =
            ArtifactEvidence::Packed(Box::new(PackedArtifactEvidence {
                base: *base,
                packs: Box::new([]),
            }));
        let store = MissingAcceptedArtifactStore;
        let detailed =
            verify_stored_artifact_detailed(&store, &artifact, Some(RuntimePolicy::Strict));
        let error = detailed.err().ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail(
                "expected detailed error for missing catalog",
            )
        })?;
        let recovery_string = error.to_string();
        proptest::prop_assert_eq!(recovery_string, "artifact evidence verification failed");
        Ok(())
    }

    #[test]
    fn valid_verified_artifact_keeps_both_success_paths() -> proptest::test_runner::TestCaseResult {
        let artifact = artifact().map_err(proptest::test_runner::TestCaseError::fail)?;
        let store = MissingAcceptedArtifactStore;
        let detailed =
            verify_stored_artifact_detailed(&store, &artifact, Some(RuntimePolicy::Strict))?;
        let public = verify_stored_artifact(&store, &artifact, Some(RuntimePolicy::Strict))?;
        proptest::prop_assert_eq!(detailed.digest(), artifact.source_digest);
        proptest::prop_assert_eq!(public, detailed);
        Ok(())
    }

    include!("registered_verification_packed_tests.rs");
}
