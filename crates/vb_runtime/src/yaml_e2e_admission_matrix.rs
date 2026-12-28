#![forbid(unsafe_code)]

use crate::admission::{
    AcceptedArtifactStore, AdmissionError, ArtifactEnvelopeError, admit_artifact_run,
};
use kani_support::fixed_random_state;
use vb_core::capability::CapabilitySet;
use vb_core::ids::{RunId, WorkflowDigest};
use vb_core::policy::RuntimePolicy;

struct RejectedEnvelope(ArtifactEnvelopeError);

impl AcceptedArtifactStore for RejectedEnvelope {
    fn load_accepted_artifact(
        &self,
        _: WorkflowDigest,
    ) -> Result<vb_storage::AcceptedArtifact, ArtifactEnvelopeError> {
        Err(self.0.clone())
    }
}

// Admission consumes the verifier's envelope result. An envelope cannot
// self-certify by supplying a gate count and a set of boolean proof flags.

// Kani #5101: fixed hash keys. No assertion depends on map iteration order.
#[kani::proof]
#[kani::stub(std::hash::RandomState::new, fixed_random_state)]
fn yaml_e2e_admission_matrix() {
    let run = RunId::new(kani::any());
    let digest = WorkflowDigest::from_bytes(kani::any());
    let found = WorkflowDigest::from_bytes(kani::any());
    let count = kani::any();
    let required = kani::any();
    let error = match kani::any::<u8>() {
        0 => ArtifactEnvelopeError::ArtifactNotFound { digest },
        1 => ArtifactEnvelopeError::InvalidGateCount {
            found: count,
            required,
        },
        2 => ArtifactEnvelopeError::ArtifactDigestMismatch {
            requested: digest,
            found,
        },
        _ => ArtifactEnvelopeError::ArtifactEvidenceInvalid,
    };
    let policy = match kani::any::<u8>() {
        0 => RuntimePolicy::Strict,
        1 => RuntimePolicy::Journaled,
        _ => RuntimePolicy::Relaxed,
    };
    let result = admit_artifact_run(
        &RejectedEnvelope(error.clone()),
        policy,
        run,
        digest,
        CapabilitySet::empty(),
    );
    if policy == RuntimePolicy::Relaxed {
        let Ok(record) = result else {
            panic!("relaxed policy accepts a direct run")
        };
        assert_eq!(record.run_id(), run);
        assert_eq!(record.artifact_digest(), digest);
        return;
    }
    match error {
        ArtifactEnvelopeError::ArtifactNotFound { .. } => assert!(
            matches!(result,Err(AdmissionError::ArtifactNotFound{digest:actual}) if actual == digest)
        ),
        ArtifactEnvelopeError::InvalidGateCount { .. } => assert!(
            matches!(result,Err(AdmissionError::ArtifactInvalidGateCount{found:actual,required:expected}) if actual == count && expected == required)
        ),
        ArtifactEnvelopeError::ArtifactDigestMismatch { .. } => assert!(
            matches!(result,Err(AdmissionError::ArtifactDigestMismatch{requested,found:actual}) if requested == digest && actual == found)
        ),
        ArtifactEnvelopeError::ArtifactEvidenceInvalid => assert!(matches!(
            result,
            Err(AdmissionError::ArtifactInvalidProofFlag { flag: "evidence" })
        )),
        _ => panic!("unexpected fixture error"),
    }
}
