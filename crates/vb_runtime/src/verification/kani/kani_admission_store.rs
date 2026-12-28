#![forbid(unsafe_code)]

use crate::admission::{
    AcceptedArtifactStore, AlwaysPresentArtifactStore, ArtifactEnvelopeError,
    MissingAcceptedArtifactStore,
};
use vb_core::ids::WorkflowDigest;

// The disk-backed store is exercised in tests/admission_store.rs. Here the
// production sentinel stores accept every possible lookup digest.
#[kani::proof]
fn missing_store_preserves_lookup_digest() {
    let requested = WorkflowDigest::from_bytes(kani::any());
    let result = MissingAcceptedArtifactStore.load_accepted_artifact(requested);
    assert!(matches!(result,
        Err(ArtifactEnvelopeError::ArtifactNotFound { digest }) if digest == requested
    ));
}

#[kani::proof]
fn presence_only_store_carries_no_verified_evidence() {
    let requested = WorkflowDigest::from_bytes(kani::any());
    let Ok(artifact) = AlwaysPresentArtifactStore.load_accepted_artifact(requested) else {
        panic!("presence-only store must return an envelope");
    };
    assert_eq!(artifact.digest, requested);
    assert_eq!(artifact.source_digest, requested);
    assert_eq!(artifact.verification.digest, requested);
    assert!(matches!(
        artifact.verification.evidence,
        vb_core::artifact::ArtifactEvidence::Unverified
    ));
}
