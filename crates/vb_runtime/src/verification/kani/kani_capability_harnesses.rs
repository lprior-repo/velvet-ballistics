#![forbid(unsafe_code)]

use crate::admission::{
    AcceptedArtifactStore, AdmissionError, AlwaysPresentArtifactStore, ArtifactEnvelopeError,
    REQUIRED_GATE_COUNT, admit_rejected_envelope, check_capability,
};
use kani_support::fixed_random_state;
use vb_core::capability::{Capability, CapabilitySet};
use vb_core::ids::{ActionId, RunId, WorkflowDigest};
use vb_core::policy::RuntimePolicy;

#[cfg(kani)]
mod kani_capability_harnesses {
    use super::*;
    use crate::admission::MissingAcceptedArtifactStore;

    // Grants use nonempty exact string equality. A common prefix and two
    // different suffixes cover both equality outcomes without lossy decoding.
    fn arbitrary_capability_name() -> Box<str> {
        if kani::any() {
            "net.a".into()
        } else {
            "net.b".into()
        }
    }

    struct MalformedArtifactStore;

    impl AcceptedArtifactStore for MalformedArtifactStore {
        fn load_accepted_artifact(
            &self,
            _artifact_digest: WorkflowDigest,
        ) -> Result<vb_storage::admission::AcceptedArtifact, ArtifactEnvelopeError> {
            Err(ArtifactEnvelopeError::PostcardDecodeFailed)
        }
    }

    struct InvalidGateCountStore;

    impl AcceptedArtifactStore for InvalidGateCountStore {
        fn load_accepted_artifact(
            &self,
            _artifact_digest: WorkflowDigest,
        ) -> Result<vb_storage::admission::AcceptedArtifact, ArtifactEnvelopeError> {
            Err(ArtifactEnvelopeError::InvalidGateCount {
                found: 0,
                required: REQUIRED_GATE_COUNT,
            })
        }
    }

    struct InvalidProofFlagStore;

    impl AcceptedArtifactStore for InvalidProofFlagStore {
        fn load_accepted_artifact(
            &self,
            _artifact_digest: WorkflowDigest,
        ) -> Result<vb_storage::admission::AcceptedArtifact, ArtifactEnvelopeError> {
            Err(ArtifactEnvelopeError::MissingRequiredProofFlagBounded)
        }
    }

    struct MismatchedStore;

    impl AcceptedArtifactStore for MismatchedStore {
        fn load_accepted_artifact(
            &self,
            digest: WorkflowDigest,
        ) -> Result<vb_storage::admission::AcceptedArtifact, ArtifactEnvelopeError> {
            let mut artifact = AlwaysPresentArtifactStore.load_accepted_artifact(digest)?;
            artifact.verification.digest = WorkflowDigest::from_bytes([0x22; 32]);
            Ok(artifact)
        }
    }

    fn strict_admission_with_store(
        store: &dyn AcceptedArtifactStore,
    ) -> Result<crate::admission::RunAdmission, AdmissionError> {
        let digest = WorkflowDigest::from_bytes([0xA5; 32]);
        admit_rejected_envelope(
            store,
            RuntimePolicy::Strict,
            RunId::new(1),
            digest,
            CapabilitySet::empty(),
        )
    }

    // Kani #5101: fixed hash keys. No assertion depends on map iteration order.
    #[kani::proof]
    #[kani::stub(std::hash::RandomState::new, fixed_random_state)]
    fn strict_admission_invalid_artifact_cases_reject() {
        let missing = strict_admission_with_store(&MissingAcceptedArtifactStore);
        kani::assert(
            matches!(missing, Err(AdmissionError::ArtifactNotFound { .. })),
            "missing artifact rejects strict admission",
        );

        let malformed = strict_admission_with_store(&MalformedArtifactStore);
        kani::assert(
            matches!(malformed, Err(AdmissionError::ArtifactEnvelopeDecodeFailed)),
            "malformed artifact decode rejects strict admission",
        );

        let gate_count = strict_admission_with_store(&InvalidGateCountStore);
        kani::assert(
            matches!(
                gate_count,
                Err(AdmissionError::ArtifactInvalidGateCount { .. })
            ),
            "invalid gate count rejects strict admission",
        );

        let proof_flag = strict_admission_with_store(&InvalidProofFlagStore);
        kani::assert(
            matches!(
                proof_flag,
                Err(AdmissionError::ArtifactInvalidProofFlag { .. })
            ),
            "invalid proof flag rejects strict admission",
        );
    }

    #[kani::proof]
    fn strict_admission_invalid_capability_rejects() {
        let action = ActionId::new(kani::any());
        let required = Capability::new(arbitrary_capability_name(), action);
        let capability = check_capability(action, &required, &CapabilitySet::empty());
        kani::assert(
            matches!(capability, Err(AdmissionError::CapabilityDenied { .. })),
            "invalid capability grant rejects strict admission",
        );
    }

    // Kani #5101: fixed hash keys. No assertion depends on map iteration order.
    #[kani::proof]
    #[kani::stub(std::hash::RandomState::new, fixed_random_state)]
    fn strict_admission_digest_mismatch_rejects_required_blocker() {
        let requested_digest = WorkflowDigest::from_bytes([0x11; 32]);
        let stored_digest = WorkflowDigest::from_bytes([0x22; 32]);
        let store = MismatchedStore;
        let result = admit_rejected_envelope(
            &store,
            RuntimePolicy::Strict,
            RunId::new(3),
            requested_digest,
            CapabilitySet::empty(),
        );

        kani::assert(
            matches!(result, Err(AdmissionError::ArtifactDigestMismatch { requested, found })
                if requested == requested_digest && found == stored_digest),
            "digest mismatch must reject before admission",
        );
    }

    // Kani #5101: fixed hash keys. No assertion depends on map iteration order.
    #[kani::proof]
    #[kani::stub(std::hash::RandomState::new, fixed_random_state)]
    fn strict_legacy_presence_only_bypass_rejects_required_blocker() {
        let digest = WorkflowDigest::from_bytes([0x33; 32]);
        let store = MissingAcceptedArtifactStore;
        let result = admit_rejected_envelope(
            &store,
            RuntimePolicy::Strict,
            RunId::new(4),
            digest,
            CapabilitySet::empty(),
        );

        kani::assert(
            result.is_err(),
            "strict presence-only bypass must reject before admission",
        );
    }

    #[kani::proof]
    fn strict_admission_current_ir_version_admits() {
        use vb_storage::compat::{
            CURRENT_IR_VERSION, CompatDecision, CompatDigests, SchemaVersion,
            artifact_ir_version_inputs,
        };

        // These are the inputs and the live-effect decision used by
        // check_artifact_ir_version. Symbolic provenance covers any digest
        // without executing BLAKE3's unsupported CPUID inline assembly.
        let held = SchemaVersion::new(kani::any(), kani::any(), kani::any());
        let decision = CompatDecision::decide(
            artifact_ir_version_inputs(held),
            CompatDigests {
                rule_digest: kani::any(),
                old_schema_digest: kani::any(),
                new_schema_digest: kani::any(),
            },
        );
        assert_eq!(
            crate::admission::permits_live_ir(&decision),
            held.major == CURRENT_IR_VERSION.major
        );
    }

    // One grant, and memcmp can inspect at most five bytes ("net.a" or
    // "net.b"). A sixth guard evaluation exits the byte-comparison loop.
    #[kani::proof]
    #[kani::unwind(6)]
    fn check_capability_harness() {
        let req_action: u16 = kani::any();
        let grant_action: u16 = kani::any();
        let req_action_id = ActionId::new(req_action);
        let grant_action_id = ActionId::new(grant_action);

        let req_name = if kani::any() {
            Box::<str>::from("")
        } else {
            arbitrary_capability_name()
        };
        let grant_name = if kani::any() {
            Box::<str>::from("")
        } else {
            arbitrary_capability_name()
        };
        let expected = req_action == grant_action && !req_name.is_empty() && req_name == grant_name;
        let required = Capability::new(req_name, req_action_id);
        let grant = Capability::new(grant_name, grant_action_id);
        let granted = CapabilitySet::from_grants(Box::new([grant]));
        let result = check_capability(req_action_id, &required, &granted);
        if expected {
            assert!(result.is_ok());
        } else {
            assert!(
                matches!(result, Err(AdmissionError::CapabilityDenied { action, required: denied, granted: actual })
                if action == req_action_id && denied == required && actual == granted)
            );
        }
    }

    // Each following proof has one grant. Search and destruction visit at
    // most one entry. Equal-length comparisons inspect at most five bytes
    // and then exit (the longer .api grant differs in length).
    #[kani::proof]
    #[kani::unwind(6)]
    fn check_capability_grants_exact_match() {
        let action_id = ActionId::new(7);
        let name = arbitrary_capability_name();
        let required = Capability::new(name.clone(), action_id);
        let exact = CapabilitySet::from_grants(Box::new([Capability::new(name, action_id)]));

        kani::assert(
            check_capability(action_id, &required, &exact).is_ok(),
            "exact grant is accepted",
        );
    }

    #[kani::proof]
    #[kani::unwind(6)]
    fn check_capability_action_match_name_grants() {
        let action_id = ActionId::new(1);
        let name = arbitrary_capability_name();
        let required = Capability::new(name.clone(), action_id);
        let grant = Capability::new(name, action_id);
        let granted = CapabilitySet::from_grants(Box::new([grant]));

        let result = check_capability(action_id, &required, &granted);
        kani::assert(result.is_ok(), "action match + name grants → Ok");
    }

    #[kani::proof]
    #[kani::unwind(6)]
    fn check_capability_action_match_name_denies() {
        let action_id = ActionId::new(1);
        let req_name = arbitrary_capability_name();
        let grant_name = Box::<str>::from("net.c");
        let required = Capability::new(req_name, action_id);
        let grant = Capability::new(grant_name, action_id);
        let granted = CapabilitySet::from_grants(Box::new([grant]));

        let result = check_capability(action_id, &required, &granted);
        kani::assert(
            matches!(&result, Err(AdmissionError::CapabilityDenied { .. })),
            "action match + name denies -> CapabilityDenied",
        );
    }

    #[kani::proof]
    #[kani::unwind(6)]
    fn check_capability_action_mismatch_name_grants() {
        let action_id = ActionId::new(1);
        let name = arbitrary_capability_name();
        let required = Capability::new(name.clone(), action_id);
        let grant = Capability::new(name, ActionId::new(99));
        let granted = CapabilitySet::from_grants(Box::new([grant]));

        let result = check_capability(action_id, &required, &granted);
        kani::assert(
            matches!(&result, Err(AdmissionError::CapabilityDenied { .. })),
            "action mismatch -> CapabilityDenied regardless of name",
        );
    }

    #[kani::proof]
    #[kani::unwind(6)]
    fn check_capability_action_mismatch_name_denies() {
        let action_id = ActionId::new(1);
        let req_name = arbitrary_capability_name();
        let grant_name = arbitrary_capability_name();
        let required = Capability::new(req_name, action_id);
        let grant = Capability::new(grant_name, ActionId::new(99));
        let granted = CapabilitySet::from_grants(Box::new([grant]));

        let result = check_capability(action_id, &required, &granted);
        kani::assert(
            matches!(&result, Err(AdmissionError::CapabilityDenied { .. })),
            "action mismatch + name denies -> CapabilityDenied",
        );
    }

    #[kani::proof]
    #[kani::unwind(6)]
    fn check_capability_hierarchical_rejects_subpath() {
        let action_id = ActionId::new(1);
        let req_name = arbitrary_capability_name();
        let grant_name = if &*req_name == "net.a" {
            "net.a.api"
        } else {
            "net.b.api"
        };
        let required = Capability::new(req_name, action_id);
        let grant = Capability::new(Box::from(grant_name), action_id);
        let granted = CapabilitySet::from_grants(Box::new([grant]));

        let result = check_capability(action_id, &required, &granted);
        kani::assert(
            matches!(&result, Err(AdmissionError::CapabilityDenied { .. })),
            "prefix grant must not satisfy subpath requirement",
        );
    }

    #[kani::proof]
    #[kani::unwind(6)]
    fn check_capability_partial_segment_rejected() {
        let action_id = ActionId::new(1);
        let req_name = arbitrary_capability_name();
        let grant_name = Box::<str>::from("net");
        let required = Capability::new(req_name, action_id);
        let grant = Capability::new(grant_name, action_id);
        let granted = CapabilitySet::from_grants(Box::new([grant]));

        let result = check_capability(action_id, &required, &granted);
        kani::assert(
            matches!(&result, Err(AdmissionError::CapabilityDenied { .. })),
            "partial segment must not grant",
        );
    }
}
