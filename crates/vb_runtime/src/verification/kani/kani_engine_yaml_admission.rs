#![forbid(unsafe_code)]

use crate::admission::{
    AcceptedArtifactStore, AdmissionError, AlwaysPresentArtifactStore, ArtifactEnvelopeError,
    admit_artifact_run, check_capability,
};
use kani_support::fixed_random_state;
use vb_core::capability::{Capability, CapabilitySet};
use vb_core::ids::{ActionId, RunId, WorkflowDigest};
use vb_core::policy::RuntimePolicy;

struct ErrorStore {
    error: ArtifactEnvelopeError,
}

impl AcceptedArtifactStore for ErrorStore {
    fn load_accepted_artifact(
        &self,
        _artifact_digest: WorkflowDigest,
    ) -> Result<vb_storage::admission::AcceptedArtifact, ArtifactEnvelopeError> {
        Err(self.error.clone())
    }
}

fn digest(byte: u8) -> WorkflowDigest {
    WorkflowDigest::from_bytes([byte; 32])
}

// Kani #5101: fixed hash keys. No assertion depends on map iteration order.
#[kani::proof]
#[kani::stub(std::hash::RandomState::new, fixed_random_state)]
#[kani::unwind(64)]
fn engine_yaml_admission_rejects_raw_ir() {
    let artifact_digest = digest(0x11);
    let store = ErrorStore {
        error: ArtifactEnvelopeError::PostcardDecodeFailed,
    };
    let result = crate::admission::admit_rejected_envelope(
        &store,
        RuntimePolicy::Strict,
        RunId::new(1),
        artifact_digest,
        CapabilitySet::empty(),
    );
    kani::assert(
        matches!(result, Err(AdmissionError::ArtifactEnvelopeDecodeFailed)),
        "raw IR bytes must not admit as an accepted artifact",
    );
}

// Kani #5101: fixed hash keys. No assertion depends on map iteration order.
#[kani::proof]
#[kani::stub(std::hash::RandomState::new, fixed_random_state)]
#[kani::unwind(64)]
fn engine_yaml_admission_rejects_dummy_proof() {
    // AlwaysPresent sets every historical flag. Its unverified evidence must
    // still fail the registered verifier, even for a matching digest.
    let store = AlwaysPresentArtifactStore;
    let artifact_digest = WorkflowDigest::from_bytes(kani::any());
    let Ok(artifact) = store.load_accepted_artifact(artifact_digest) else {
        panic!("expected an envelope from AlwaysPresentArtifactStore")
    };
    let result =
        crate::admission::verify_stored_artifact(&store, &artifact, Some(RuntimePolicy::Strict));
    assert!(matches!(
        result,
        Err(ArtifactEnvelopeError::ArtifactEvidenceInvalid)
    ));
}

// Kani #5101: fixed hash keys. No assertion depends on map iteration order.
#[kani::proof]
#[kani::stub(std::hash::RandomState::new, fixed_random_state)]
#[kani::unwind(64)]
fn engine_yaml_admission_rejects_digest_mismatch() {
    let requested_digest = digest(0x33);
    let store = ErrorStore {
        error: ArtifactEnvelopeError::ArtifactNotFound {
            digest: requested_digest,
        },
    };
    let result = admit_artifact_run(
        &store,
        RuntimePolicy::Strict,
        RunId::new(3),
        requested_digest,
        CapabilitySet::empty(),
    );
    kani::assert(
        matches!(result, Err(AdmissionError::ArtifactNotFound { digest }) if digest == requested_digest),
        "digest mismatch or missing accepted artifact must reject",
    );
}

#[kani::proof]
#[kani::unwind(64)]
fn engine_yaml_admission_requires_capability_gate() {
    let action_id = ActionId::new(kani::any());
    let required = Capability::new("network.egress".into(), action_id);
    let result = check_capability(action_id, &required, &CapabilitySet::empty());
    assert!(matches!(result,
        Err(AdmissionError::CapabilityDenied { action, required: denied, granted })
        if action == action_id && denied == required && granted.is_empty()
    ));
}
