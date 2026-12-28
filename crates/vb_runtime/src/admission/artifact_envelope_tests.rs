#[cfg(test)]
mod artifact_envelope_bdd_tests {
    use crate::admission::{
        AcceptedArtifactStore, AdmissionError, ArtifactEnvelopeError, ArtifactStore,
        admit_artifact_run, admit_run_with_budget, validate_accepted_artifact_envelope,
    };
    use vb_core::budget::{AggregateResourceBudget, AggregateResourceCapacity};
    use vb_core::capability::CapabilitySet;
    use vb_core::ids::{ActionId, RunId, WorkflowDigest};
    use vb_core::policy::RuntimePolicy;
    use vb_storage::admission::AcceptedArtifact;

    fn valid_artifact() -> Result<AcceptedArtifact, ArtifactEnvelopeError> {
        crate::admission::tests::evidence_test_support::accepted_artifact_with_caps(Box::new([]))
            .map_err(|_| ArtifactEnvelopeError::ArtifactEvidenceInvalid)
    }

    struct NotFoundStore;
    impl AcceptedArtifactStore for NotFoundStore {
        fn load_accepted_artifact(
            &self,
            digest: WorkflowDigest,
        ) -> Result<AcceptedArtifact, ArtifactEnvelopeError> {
            Err(ArtifactEnvelopeError::ArtifactNotFound { digest })
        }
    }

    struct CorruptBytesStore;
    impl AcceptedArtifactStore for CorruptBytesStore {
        fn load_accepted_artifact(
            &self,
            _digest: WorkflowDigest,
        ) -> Result<AcceptedArtifact, ArtifactEnvelopeError> {
            let corrupt_bytes = vec![0xFF, 0xFE, 0xFD];
            let artifact: Result<AcceptedArtifact, _> = postcard::from_bytes(&corrupt_bytes);
            artifact.map_err(|_| ArtifactEnvelopeError::PostcardDecodeFailed)
        }
    }

    struct WrongGateCountStore {
        gate_count: u8,
    }
    impl WrongGateCountStore {
        fn new(gate_count: u8) -> Self {
            Self { gate_count }
        }
    }
    impl AcceptedArtifactStore for WrongGateCountStore {
        fn load_accepted_artifact(
            &self,
            _digest: WorkflowDigest,
        ) -> Result<AcceptedArtifact, ArtifactEnvelopeError> {
            let mut artifact = valid_artifact()?;
            let proof = &mut artifact.verification;
            proof.gate_count = self.gate_count;
            validate_accepted_artifact_envelope(self, &artifact)?;
            Ok(artifact)
        }
    }

    struct TamperedProofStore {
        flag: ProofFlagVariant,
    }
    enum ProofFlagVariant {
        Bounded,
        TaintSafe,
        RetrySafe,
        Durable,
        Replayable,
        IdempotencyVerified,
    }
    impl TamperedProofStore {
        fn new(flag: ProofFlagVariant) -> Self {
            Self { flag }
        }
    }
    impl AcceptedArtifactStore for TamperedProofStore {
        fn load_accepted_artifact(
            &self,
            _digest: WorkflowDigest,
        ) -> Result<AcceptedArtifact, ArtifactEnvelopeError> {
            let mut artifact = valid_artifact()?;
            let proof = &mut artifact.verification;
            match self.flag {
                ProofFlagVariant::Bounded => proof.bounded_claimed = false,
                ProofFlagVariant::TaintSafe => proof.taint_safe_claimed = true,
                ProofFlagVariant::RetrySafe => proof.retry_safe_claimed = true,
                ProofFlagVariant::Durable => proof.durable = true,
                ProofFlagVariant::Replayable => proof.replayable_claimed = true,
                ProofFlagVariant::IdempotencyVerified => proof.idempotency_verified_claimed = false,
            }
            validate_accepted_artifact_envelope(self, &artifact)?;
            Ok(artifact)
        }
    }

    struct MissingAttestationStore {
        keyed: Box<[ActionId]>,
        attested: Box<[ActionId]>,
    }
    impl MissingAttestationStore {
        fn new(keyed: Box<[ActionId]>, attested: Box<[ActionId]>) -> Self {
            Self { keyed, attested }
        }
    }
    impl AcceptedArtifactStore for MissingAttestationStore {
        fn load_accepted_artifact(
            &self,
            _digest: WorkflowDigest,
        ) -> Result<AcceptedArtifact, ArtifactEnvelopeError> {
            let mut artifact = valid_artifact()?;
            let proof = &mut artifact.verification;
            proof.idempotency_keyed = self.keyed.clone();
            proof.idempotency_attested = self.attested.clone();
            validate_accepted_artifact_envelope(self, &artifact)?;
            Ok(artifact)
        }
    }

    struct DigestMismatchStore;
    impl DigestMismatchStore {
        fn new(_inner_digest: WorkflowDigest) -> Self {
            Self
        }
    }
    impl AcceptedArtifactStore for DigestMismatchStore {
        fn load_accepted_artifact(
            &self,
            _requested_digest: WorkflowDigest,
        ) -> Result<AcceptedArtifact, ArtifactEnvelopeError> {
            valid_artifact()
        }
    }

    struct SimpleArtifactStore {
        exists: bool,
    }
    impl SimpleArtifactStore {
        fn new(exists: bool) -> Self {
            Self { exists }
        }
    }
    impl ArtifactStore for SimpleArtifactStore {
        fn compiled_ir_exists(&self, _digest: WorkflowDigest) -> bool {
            self.exists
        }
    }

    #[test]
    fn load_accepted_artifact_returns_not_found_for_unknown_digest() {
        let store = NotFoundStore;
        let unknown_digest = WorkflowDigest::from_bytes([0x42_u8; 32]);

        let result = store.load_accepted_artifact(unknown_digest);

        assert!(
            matches!(
                result,
                Err(ArtifactEnvelopeError::ArtifactNotFound { digest })
                if digest == unknown_digest
            ),
            "expected ArtifactNotFound for unknown digest, got {:?}",
            result
        );
    }

    #[test]
    fn load_accepted_artifact_returns_postcard_decode_failed_for_corrupt_bytes() {
        let store = CorruptBytesStore;
        let digest = WorkflowDigest::from_bytes([0x42_u8; 32]);

        let result = store.load_accepted_artifact(digest);

        assert!(
            matches!(result, Err(ArtifactEnvelopeError::PostcardDecodeFailed)),
            "expected PostcardDecodeFailed for corrupt bytes, got {:?}",
            result
        );
    }

    #[test]
    fn load_accepted_artifact_rejects_fabricated_gate_count() {
        let store = WrongGateCountStore::new(7);
        let digest = WorkflowDigest::from_bytes([0x42_u8; 32]);

        let result = store.load_accepted_artifact(digest);

        assert!(
            matches!(result, Err(ArtifactEnvelopeError::ArtifactEvidenceInvalid)),
            "expected ArtifactEvidenceInvalid, got {:?}",
            result
        );
    }

    #[test]
    fn load_accepted_artifact_rejects_changed_bounded_metadata() {
        let store = TamperedProofStore::new(ProofFlagVariant::Bounded);
        let digest = WorkflowDigest::from_bytes([0x42_u8; 32]);

        let result = store.load_accepted_artifact(digest);

        assert!(
            matches!(result, Err(ArtifactEnvelopeError::ArtifactEvidenceInvalid)),
            "expected ArtifactEvidenceInvalid (legacy field Bounded, got {:?}",
            result
        );
    }

    #[test]
    fn load_accepted_artifact_rejects_forged_taint_safe_claim() {
        let store = TamperedProofStore::new(ProofFlagVariant::TaintSafe);
        let digest = WorkflowDigest::from_bytes([0x42_u8; 32]);

        let result = store.load_accepted_artifact(digest);

        assert!(
            matches!(result, Err(ArtifactEnvelopeError::ArtifactEvidenceInvalid)),
            "expected ArtifactEvidenceInvalid (legacy field TaintSafe, got {:?}",
            result
        );
    }

    #[test]
    fn load_accepted_artifact_rejects_forged_retry_safe_claim() {
        let store = TamperedProofStore::new(ProofFlagVariant::RetrySafe);
        let digest = WorkflowDigest::from_bytes([0x42_u8; 32]);

        let result = store.load_accepted_artifact(digest);

        assert!(
            matches!(result, Err(ArtifactEnvelopeError::ArtifactEvidenceInvalid)),
            "expected ArtifactEvidenceInvalid (legacy field RetrySafe, got {:?}",
            result
        );
    }

    #[test]
    fn load_accepted_artifact_rejects_forged_durable_claim() {
        let store = TamperedProofStore::new(ProofFlagVariant::Durable);
        let digest = WorkflowDigest::from_bytes([0x42_u8; 32]);

        let result = store.load_accepted_artifact(digest);

        assert!(
            matches!(result, Err(ArtifactEnvelopeError::ArtifactEvidenceInvalid)),
            "expected ArtifactEvidenceInvalid (legacy field Durable, got {:?}",
            result
        );
    }

    #[test]
    fn load_accepted_artifact_rejects_forged_replayable_claim() {
        let store = TamperedProofStore::new(ProofFlagVariant::Replayable);
        let digest = WorkflowDigest::from_bytes([0x42_u8; 32]);

        let result = store.load_accepted_artifact(digest);

        assert!(
            matches!(result, Err(ArtifactEnvelopeError::ArtifactEvidenceInvalid)),
            "expected ArtifactEvidenceInvalid (legacy field Replayable, got {:?}",
            result
        );
    }

    #[test]
    fn load_accepted_artifact_rejects_changed_idempotency_verified_metadata() {
        let store = TamperedProofStore::new(ProofFlagVariant::IdempotencyVerified);
        let digest = WorkflowDigest::from_bytes([0x42_u8; 32]);

        let result = store.load_accepted_artifact(digest);

        assert!(
            matches!(result, Err(ArtifactEnvelopeError::ArtifactEvidenceInvalid)),
            "expected ArtifactEvidenceInvalid (legacy field IdempotencyVerified, got {:?}",
            result
        );
    }

    #[test]
    fn admit_artifact_run_returns_digest_mismatch_when_stored_digest_differs()
    -> proptest::test_runner::TestCaseResult {
        let requested_digest = WorkflowDigest::from_bytes([0xAA_u8; 32]);
        let stored_digest = valid_artifact()
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?
            .digest;
        let store = DigestMismatchStore::new(stored_digest);
        let run_id = RunId::new(1);
        let caps = CapabilitySet::empty();

        let result = admit_artifact_run(
            &store,
            RuntimePolicy::Strict,
            run_id,
            requested_digest,
            caps,
        );

        proptest::prop_assert!(
            matches!(
                result,
                Err(AdmissionError::ArtifactDigestMismatch {
                    requested,
                    found
                }) if requested == requested_digest && found == stored_digest
            ),
            "expected ArtifactDigestMismatch with requested={requested_digest:?}, found={stored_digest:?}, got {:?}",
            result
        );
        Ok(())
    }

    #[test]
    fn admit_run_with_budget_returns_resource_capacity_exceeded_when_budget_too_large() {
        let digest = WorkflowDigest::from_bytes([0xCC_u8; 32]);
        let run_id = RunId::new(1);
        let caps = CapabilitySet::empty();
        let store = SimpleArtifactStore::new(true);

        let requested_budget = AggregateResourceBudget {
            max_steps_executable: 10,
            max_action_tickets: 5,
            max_parallel_in_flight: 2,
            max_retries_per_action: 3,
            max_gather_pages: 4,
            max_gather_items: 5,
            max_for_each_iterations: 6,
            max_together_branches: 2,
            max_repeat_attempts: 3,
            max_run_time_seconds: 60,
            max_result_bytes: 1024,
            max_total_slots_written: 512,
            max_timer_entries: 8,
            max_trace_events: 9,
            max_queue_depth: 10,
            max_journal_batch_bytes: 4096,
            max_ipc_payload_bytes: 2048,
            max_blob_bytes: 8192,
            max_input_bytes: 1024,
            max_step_budget_per_tick: 100,
            max_transitions_per_tick: 200,
            max_open_gates: 0,
            max_signal_subscriptions: 0,
            max_incident_emissions: 0,
            max_transitions: 0,
            max_journal_bytes_total: 0,
            max_value_store_entries: 0,
            max_cost_units: 0,
        };

        let available_capacity = AggregateResourceCapacity {
            max_steps_executable: 5,
            max_action_tickets: 10,
            max_parallel_in_flight: 5,
            max_gather_pages: 10,
            max_gather_items: 10,
            max_result_bytes: 2048,
            max_total_slots_written: 1024,
            max_timer_entries: 16,
            max_trace_events: 18,
            max_active_runs: 8,
            max_queue_depth: 20,
            max_journal_batch_bytes: 8192,
            max_ipc_payload_bytes: 4096,
            max_blob_bytes: 16_384,
            max_input_bytes: 2048,
            max_step_budget_per_tick: 200,
            max_transitions_per_tick: 400,
            max_open_gates: u64::MAX,
            max_signal_subscriptions: u64::MAX,
            max_incident_emissions: u64::MAX,
            max_transitions: u64::MAX,
            max_journal_bytes_total: u64::MAX,
            max_value_store_entries: u64::MAX,
            max_cost_units: u64::MAX,
            tenant_quota_cost_units: u64::MAX,
            global_quota_cost_units: u64::MAX,
        };

        let result = admit_run_with_budget(
            &store,
            RuntimePolicy::Strict,
            digest,
            run_id,
            caps,
            requested_budget,
            available_capacity,
        );

        assert!(
            matches!(
                result,
                Err(AdmissionError::ResourceCapacityExceeded {
                    resource: "max_steps_executable",
                    requested: 10,
                    available: 5
                })
            ),
            "expected ResourceCapacityExceeded for max_steps_executable, got {:?}",
            result
        );
    }

    #[test]
    fn load_accepted_artifact_rejects_unbound_idempotency_attestation() {
        let action = ActionId::new(99);
        let store = MissingAttestationStore::new(Box::new([action]), Box::new([]));
        let digest = WorkflowDigest::from_bytes([0xDD_u8; 32]);

        let result = store.load_accepted_artifact(digest);

        assert!(
            matches!(result, Err(ArtifactEnvelopeError::ArtifactEvidenceInvalid)),
            "expected MissingIdempotencyAttestation for action {action:?}, got {:?}",
            result
        );
    }

    proptest::proptest! {
        #![proptest_config(proptest::test_runner::Config::with_cases(16))]
        #[test]
        fn slice_d_stored_envelope(tail in proptest::collection::vec(proptest::prelude::any::<u8>(), 1..128)) {
            use vb_storage::CompiledIrRecord;
            let artifact = valid_artifact()?;
            let mut bytes = postcard::to_allocvec(&artifact)?;
            let dir = tempfile::tempdir()?;
            let journal = std::sync::Arc::new(vb_storage::FjallJournal::open(dir.path(), None)?);
            let store = crate::admission::StorageArtifactStore::new(journal.clone());
            journal.put_compiled_ir(&CompiledIrRecord { digest: artifact.digest, ir: bytes.clone() })?;
            proptest::prop_assert_eq!(store.load_accepted_artifact(artifact.digest)?, artifact.clone());
            let requested = WorkflowDigest::from_bytes(blake3::hash(&bytes).into());
            journal.put_compiled_ir(&CompiledIrRecord { digest: requested, ir: bytes.clone() })?;
            proptest::prop_assert_eq!(store.load_accepted_artifact(requested),
                Err(ArtifactEnvelopeError::ArtifactDigestMismatch { requested, found: artifact.digest }));
            bytes.extend(tail);
            let digest = WorkflowDigest::from_bytes(blake3::hash(&bytes).into());
            journal.put_compiled_ir(&CompiledIrRecord { digest, ir: bytes })?;
            proptest::prop_assert_eq!(store.load_accepted_artifact(digest), Err(ArtifactEnvelopeError::PostcardDecodeFailed));
        }
    }

    #[test]
    fn storage_artifact_store_rejects_trailing_bytes_after_envelope()
    -> proptest::test_runner::TestCaseResult {
        let artifact = valid_artifact()?;
        let mut encoded = postcard::to_allocvec(&artifact)?;
        encoded.push(0xAA);
        let dir = tempfile::tempdir()?;
        let journal = std::sync::Arc::new(vb_storage::FjallJournal::open(dir.path(), None)?);
        let trailing_digest = WorkflowDigest::from_bytes(*blake3::hash(&encoded).as_bytes());
        journal.put_compiled_ir(&vb_storage::CompiledIrRecord {
            digest: trailing_digest,
            ir: encoded,
        })?;
        let store = crate::admission::StorageArtifactStore::new(journal);
        proptest::prop_assert_eq!(
            store.load_accepted_artifact(trailing_digest),
            Err(ArtifactEnvelopeError::PostcardDecodeFailed)
        );
        Ok(())
    }
}

#[test]
fn a_failing_store_is_not_reported_as_a_missing_artifact() {
    use crate::admission::ArtifactEnvelopeError;
    use crate::{RecoveryFault, RuntimeError};
    use vb_core::ids::WorkflowDigest;
    let digest = WorkflowDigest::from_bytes([3; 32]);
    let refused = |error| super::unreadable_artifact(digest, error);
    assert_eq!(
        refused(vb_storage::JournalError::HeaderChecksumMismatch),
        ArtifactEnvelopeError::ArtifactNotFound { digest }
    );
    let device = refused(vb_storage::JournalError::StrictDurabilityFailed);
    assert!(matches!(
        &device,
        ArtifactEnvelopeError::StoreUnreadable { digest: found, .. } if *found == digest
    ));
    if let ArtifactEnvelopeError::StoreUnreadable { source, .. } = device {
        let error = RuntimeError::from(source);
        assert_eq!(error.recovery_fault(), RecoveryFault::Engine);
    }
}
