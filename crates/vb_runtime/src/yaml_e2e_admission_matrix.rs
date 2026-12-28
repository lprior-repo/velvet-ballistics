#![forbid(unsafe_code)]

use crate::admission::EVIDENCE_LABEL;
use crate::admission::{
    AcceptedArtifactStore, AdmissionError, ArtifactEnvelopeError, admit_rejected_envelope,
};
use kani_support::fixed_random_state;
use std::mem::ManuallyDrop;
use vb_core::capability::CapabilitySet;
use vb_core::ids::{RunId, WorkflowDigest};
use vb_core::policy::RuntimePolicy;

// Check the canonical label at compile time. The proof checks both the
// address and byte length of the exact label returned by admission.
const _: () = assert!(matches!(EVIDENCE_LABEL.as_bytes(), b"evidence"));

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
    // Split before loading so the verifier need not merge several large
    // error payloads. All three policies and all four errors remain possible.
    let kind = kani::any::<u8>();
    match kani::any::<u8>() {
        0 => check_case(
            RuntimePolicy::Strict,
            run,
            digest,
            found,
            count,
            required,
            kind,
        ),
        1 => check_case(
            RuntimePolicy::Journaled,
            run,
            digest,
            found,
            count,
            required,
            kind,
        ),
        _ => check_case(
            RuntimePolicy::Relaxed,
            run,
            digest,
            found,
            count,
            required,
            kind,
        ),
    }
}

fn check_case(
    policy: RuntimePolicy,
    run: RunId,
    digest: WorkflowDigest,
    found: WorkflowDigest,
    count: u8,
    required: u8,
    kind: u8,
) {
    let admit = |error| {
        let store = ManuallyDrop::new(RejectedEnvelope(error));
        ManuallyDrop::new(admit_rejected_envelope(
            &*store,
            policy,
            run,
            digest,
            CapabilitySet::empty(),
        ))
    };
    if policy == RuntimePolicy::Relaxed {
        let error = match kind {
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
        let outcome = admit(error);
        let Ok(record) = &*outcome else {
            panic!("relaxed policy accepts a direct run")
        };
        assert_eq!(record.run_id(), run);
        assert!(record.artifact_digest() == digest);
        return;
    }
    match kind {
        0 => assert!(
            matches!(&*admit(ArtifactEnvelopeError::ArtifactNotFound { digest }),Err(AdmissionError::ArtifactNotFound{digest:actual}) if *actual == digest)
        ),
        1 => assert!(
            matches!(&*admit(ArtifactEnvelopeError::InvalidGateCount { found:count, required }),Err(AdmissionError::ArtifactInvalidGateCount{found:actual,required:expected}) if *actual == count && *expected == required)
        ),
        2 => assert!(
            matches!(&*admit(ArtifactEnvelopeError::ArtifactDigestMismatch{requested:digest,found}),Err(AdmissionError::ArtifactDigestMismatch{requested,found:actual}) if *requested == digest && *actual == found)
        ),
        _ => assert!(matches!(
            &*admit(ArtifactEnvelopeError::ArtifactEvidenceInvalid),
            Err(AdmissionError::ArtifactInvalidProofFlag { flag }) if std::ptr::eq(*flag, EVIDENCE_LABEL)
        )),
    }
}
