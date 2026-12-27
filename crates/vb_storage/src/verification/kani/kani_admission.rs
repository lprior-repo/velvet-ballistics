#![forbid(unsafe_code)]

use crate::JournalError;
use crate::admission::{
    AcceptedArtifact, PayloadTag, VerificationProof, classify_accepted_artifact,
    is_strict_accepted_artifact_tag,
    verification::{EVIDENCE_VERSION, classify_evidence_held},
};
use crate::compat::{CURRENT_IR_VERSION, SchemaVersion};
use vb_core::WorkflowDigest;

// The submission path first classifies the artifact before allocating a journal
// sequence. Only its version participates in this decision.
#[kani::proof]
fn submit_artifact_kani() {
    let version = SchemaVersion::new(kani::any(), kani::any(), kani::any());
    let digest = WorkflowDigest::from_bytes([0; 32]);
    let artifact = AcceptedArtifact {
        digest,
        source_digest: digest,
        policy_digest: digest,
        ir: Vec::new(),
        verification: VerificationProof::new(digest, 0, false),
        accepted_at_seq: crate::EventSeq::new(0),
        required_capabilities: Box::new([]),
        action_contracts: Box::new([]),
        artifact_version: version,
    };
    let expected = if version == CURRENT_IR_VERSION {
        PayloadTag::AcceptedArtifact
    } else {
        PayloadTag::LegacyCompiledIr
    };
    assert_eq!(classify_accepted_artifact(&artifact), expected);
}

#[kani::proof]
fn submit_artifact_with_contracts_kani() {
    // Strict submission applies this gate regardless of the contract list.
    assert!(is_strict_accepted_artifact_tag(
        PayloadTag::AcceptedArtifact
    ));
    assert!(!is_strict_accepted_artifact_tag(
        PayloadTag::LegacyCompiledIr
    ));
    assert!(!is_strict_accepted_artifact_tag(
        PayloadTag::RawWorkflowParts
    ));
    assert!(!is_strict_accepted_artifact_tag(PayloadTag::Malformed));
}

#[kani::proof]
fn admit_compiled_artifact_kani() {
    let held: u16 = kani::any();
    // checked_evidence_schema sends only non-current versions to the classifier.
    if held != EVIDENCE_VERSION {
        // Both classification errors carry only version numbers. Borrow them
        // to avoid expanding drop glue for unrelated recursive journal errors.
        let error = core::mem::ManuallyDrop::new(classify_evidence_held(held));
        if matches!(held, 1 | 2) {
            assert!(
                matches!(&*error, JournalError::MigrationRequired {from, to: EVIDENCE_VERSION} if *from == held)
            );
        } else {
            assert!(
                matches!(&*error, JournalError::UnsupportedSchemaVersion {version} if *version == held)
            );
        }
    }
}

#[kani::proof]
#[kani::unwind(40)]
fn verification_proof_digest_binding() {
    let digest: WorkflowDigest = kani::any();
    let gate_count: u8 = kani::any();
    let durable: bool = kani::any();

    let proof = VerificationProof::new(digest, gate_count, durable);

    kani::assert(
        proof.digest == digest,
        "VerificationProof::new stores the exact input digest without transformation",
    );
}

#[kani::proof]
#[kani::unwind(40)]
fn verification_proof_digest_binding_relaxed() {
    let digest: WorkflowDigest = kani::any();
    let proof = VerificationProof::new(digest, 0, false);

    kani::assert(
        proof.digest == digest,
        "VerificationProof::new with gate_count=0 still preserves digest binding",
    );
}

#[kani::proof]
#[kani::unwind(40)]
fn verification_proof_all_claim_flags_unconditional() {
    let digest: WorkflowDigest = kani::any();
    let gate_count: u8 = kani::any();
    let durable: bool = kani::any();

    let proof = VerificationProof::new(digest, gate_count, durable);

    // The constructor records the digest but cannot grant evidence or claims.
    assert_eq!(proof.gate_count, 0);
    assert!(!proof.durable);
    assert!(!proof.bounded_claimed);
    assert!(!proof.taint_safe_claimed);
    assert!(!proof.retry_safe_claimed);
    assert!(!proof.replayable_claimed);
    assert!(!proof.idempotency_verified_claimed);
    assert!(matches!(
        proof.evidence,
        vb_core::artifact::ArtifactEvidence::Unverified
    ));
    assert_eq!(proof.digest, digest);
}
