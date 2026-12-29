use super::evidence_test_support::accepted_artifact_with_caps;
use crate::admission::{
    AcceptedArtifactStore, AdmissionError, ArtifactEnvelopeError, REQUIRED_GATE_COUNT,
    RunAdmission, admit_artifact_run, admit_run,
};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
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

struct RefusingStore {
    error: ArtifactEnvelopeError,
    loads: AtomicUsize,
    consulted: AtomicBool,
}

impl AcceptedArtifactStore for RefusingStore {
    fn load_accepted_artifact(
        &self,
        digest: WorkflowDigest,
    ) -> Result<AcceptedArtifact, ArtifactEnvelopeError> {
        self.loads.fetch_add(1, Ordering::Relaxed);
        if matches!(self.error, ArtifactEnvelopeError::ArtifactNotFound { .. }) {
            return Err(ArtifactEnvelopeError::ArtifactNotFound { digest });
        }
        Err(self.error.clone())
    }

    fn executor_catalog(&self) -> Option<&vb_storage::executor::ExecutorCatalog> {
        self.consulted.store(true, Ordering::Relaxed);
        None
    }
}

const REQUEST: WorkflowDigest = WorkflowDigest::from_bytes([0xA5; 32]);
const RUN: RunId = RunId::new(1);

fn check_refusal(
    error: ArtifactEnvelopeError,
    expected: AdmissionError,
) -> proptest::test_runner::TestCaseResult {
    for policy in [
        RuntimePolicy::Strict,
        RuntimePolicy::Journaled,
        RuntimePolicy::Relaxed,
    ] {
        for by_artifact in [false, true] {
            let store = RefusingStore {
                error: error.clone(),
                loads: AtomicUsize::new(0),
                consulted: AtomicBool::new(false),
            };
            let caps = CapabilitySet::empty();
            let result = if by_artifact {
                admit_artifact_run(&store, policy, RUN, REQUEST, caps)
            } else {
                admit_run(&store, policy, REQUEST, RUN, caps)
            };
            check_exit(&store, policy, result, &expected)?;
        }
    }
    Ok(())
}

fn check_exit(
    store: &RefusingStore,
    policy: RuntimePolicy,
    result: Result<RunAdmission, AdmissionError>,
    expected: &AdmissionError,
) -> proptest::test_runner::TestCaseResult {
    let relaxed = policy == RuntimePolicy::Relaxed;
    proptest::prop_assert_eq!(store.loads.load(Ordering::Relaxed), usize::from(!relaxed));
    proptest::prop_assert!(!store.consulted.load(Ordering::Relaxed));
    if relaxed {
        let admission = RunAdmission::new(REQUEST, RUN, CapabilitySet::empty(), policy);
        proptest::prop_assert_eq!(result, Ok(admission));
    } else {
        proptest::prop_assert_eq!(result.as_ref(), Err(expected));
    }
    Ok(())
}

#[test]
fn store_mismatch_and_invalid_evidence_preserve_the_refusal()
-> proptest::test_runner::TestCaseResult {
    // The store can report an inner envelope mismatch. Do not substitute the
    // outer lookup key for either field or silently reverse their roles.
    let inner = WorkflowDigest::from_bytes([0x11; 32]);
    let other = WorkflowDigest::from_bytes([0x22; 32]);
    for (requested, found) in [(REQUEST, other), (inner, other), (other, inner)] {
        let expected = AdmissionError::ArtifactDigestMismatch { requested, found };
        proptest::prop_assert_ne!(
            &expected,
            &AdmissionError::ArtifactDigestMismatch {
                requested: found,
                found: requested,
            }
        );
        check_refusal(
            ArtifactEnvelopeError::ArtifactDigestMismatch { requested, found },
            expected,
        )?;
    }
    check_refusal(
        ArtifactEnvelopeError::ArtifactEvidenceInvalid,
        AdmissionError::ArtifactInvalidProofFlag { flag: "evidence" },
    )
}

#[test]
fn store_refusals_stop_before_verification() -> proptest::test_runner::TestCaseResult {
    use ArtifactEnvelopeError as E;
    check_refusal(
        E::ArtifactNotFound { digest: REQUEST },
        AdmissionError::ArtifactNotFound { digest: REQUEST },
    )?;
    check_refusal(
        E::PostcardDecodeFailed,
        AdmissionError::ArtifactEnvelopeDecodeFailed,
    )?;
    check_refusal(
        E::InvalidGateCount {
            found: 0,
            required: REQUIRED_GATE_COUNT,
        },
        AdmissionError::ArtifactInvalidGateCount {
            found: 0,
            required: REQUIRED_GATE_COUNT,
        },
    )?;
    for (error, flag) in [
        (E::MissingRequiredProofFlagBounded, "bounded"),
        (E::MissingRequiredProofFlagTaintSafe, "taint_safe"),
        (E::MissingRequiredProofFlagRetrySafe, "retry_safe"),
        (E::MissingRequiredProofFlagDurable, "durable"),
        (E::MissingRequiredProofFlagReplayable, "replayable"),
        (
            E::MissingRequiredProofFlagIdempotencyVerified,
            "idempotency_verified",
        ),
    ] {
        check_refusal(error, AdmissionError::ArtifactInvalidProofFlag { flag })?;
    }
    Ok(())
}
