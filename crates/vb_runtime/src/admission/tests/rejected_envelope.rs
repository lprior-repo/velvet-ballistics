use super::evidence_test_support::accepted_artifact_with_caps;
use crate::admission::{AcceptedArtifactStore, AdmissionError, ArtifactEnvelopeError, admit_run};
use std::sync::atomic::{AtomicBool, Ordering};
use vb_core::action_pack::PackedArtifactEvidence;
use vb_core::artifact::ArtifactEvidence;
use vb_core::capability::CapabilitySet;
use vb_core::{RunId, RuntimePolicy, WorkflowDigest};
use vb_storage::AcceptedArtifact;

struct CatalogProbe {
    artifact: AcceptedArtifact,
    consulted: AtomicBool,
}

impl AcceptedArtifactStore for CatalogProbe {
    fn load_accepted_artifact(
        &self,
        digest: WorkflowDigest,
    ) -> Result<AcceptedArtifact, ArtifactEnvelopeError> {
        if digest == self.artifact.digest {
            Ok(self.artifact.clone())
        } else {
            Err(ArtifactEnvelopeError::ArtifactNotFound { digest })
        }
    }

    // Packed verification requests the catalog before decoding the workflow.
    fn executor_catalog(&self) -> Option<&vb_storage::executor::ExecutorCatalog> {
        self.consulted.store(true, Ordering::Relaxed);
        None
    }
}

#[test]
fn rejected_envelope_never_enters_packed_verification() -> proptest::test_runner::TestCaseResult {
    use proptest::test_runner::TestCaseError;
    let mut artifact = accepted_artifact_with_caps(Box::new([])).map_err(TestCaseError::fail)?;
    let ArtifactEvidence::Verified(base) = artifact.verification.evidence else {
        return Err(TestCaseError::fail("expected verified fixture"));
    };
    artifact.verification.evidence = ArtifactEvidence::Packed(Box::new(PackedArtifactEvidence {
        base: *base,
        packs: Box::new([]),
    }));
    let requested = artifact.digest;
    let found = WorkflowDigest::from_bytes([0x42; 32]);
    proptest::prop_assert_ne!(requested, found);
    let mut store = CatalogProbe {
        artifact,
        consulted: AtomicBool::new(false),
    };
    for policy in [RuntimePolicy::Strict, RuntimePolicy::Journaled] {
        let admit = |probe: &CatalogProbe| {
            admit_run(
                probe,
                policy,
                requested,
                RunId::new(1),
                CapabilitySet::empty(),
            )
            .map(|_| ())
        };
        store.artifact.verification.digest = found;
        proptest::prop_assert_eq!(
            admit(&store),
            Err(AdmissionError::ArtifactDigestMismatch { requested, found })
        );
        proptest::prop_assert!(!store.consulted.load(Ordering::Relaxed));

        // Repair just the envelope. The same packed payload now hits the missing catalog.
        store.artifact.verification.digest = requested;
        proptest::prop_assert_eq!(
            admit(&store),
            Err(AdmissionError::ArtifactInvalidProofFlag { flag: "evidence" })
        );
        proptest::prop_assert!(store.consulted.swap(false, Ordering::Relaxed));
    }
    Ok(())
}
