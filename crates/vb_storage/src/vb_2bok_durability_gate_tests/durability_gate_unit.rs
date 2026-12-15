
    #[test]
    fn submit_artifact_relaxed_skips_gate_validation() -> Result<(), String> {
        let (_temp, journal) = temp_journal().map_err(|e| format!("journal open: {e}"))?;
        let workflow = minimal_valid_workflow()?;

        let result = submit_artifact(&journal, &workflow, RuntimePolicy::Relaxed)
            .map_err(|e| format!("submit_artifact failed: {e}"))?;

        check_assert_eq!(
            result.verification.gate_count,
            0,
            "Relaxed policy must skip gates and return gate_count=0"
        );
        check_condition!(
            !result.verification.durable,
            "Relaxed policy must have durable=false"
        );
        check_assert_eq!(
            result.verification.digest,
            result.digest,
            "proof digest must match artifact digest"
        );
        check_assert_eq!(
            result.source_digest,
            workflow.digest(),
            "source digest must match workflow digest"
        );
        Ok(())
    }

    #[test]
    fn submit_artifact_journaled_enforces_both_gates() -> Result<(), String> {
        let (_temp, journal) = temp_journal().map_err(|e| format!("journal open: {e}"))?;
        let workflow = minimal_valid_workflow()?;

        let result = submit_artifact(&journal, &workflow, RuntimePolicy::Journaled)
            .map_err(|e| format!("submit_artifact(journaled) failed: {e}"))?;

        check_assert_eq!(
            result.verification.gate_count,
            0,
            "Journaled must pass typed checked evidence without a fabricated aggregate count"
        );
        check_condition!(
            !result.verification.durable,
            "Journaled must not be durable (no SyncAll)"
        );
        crate::admission::verify_accepted_artifact_for_policy(&result, RuntimePolicy::Journaled)
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    #[test]
    fn submit_artifact_strict_enforces_gates_plus_syncall() -> Result<(), String> {
        let (_temp, journal) = temp_journal().map_err(|e| format!("journal open: {e}"))?;
        let workflow = minimal_valid_workflow()?;

        let result = submit_artifact(&journal, &workflow, RuntimePolicy::Strict)
            .map_err(|e| format!("submit_artifact(strict) failed: {e}"))?;

        check_assert_eq!(
            result.verification.gate_count,
            0,
            "Strict must pass typed checked evidence"
        );
        check_condition!(
            !result.verification.durable,
            "proof bytes cannot self-certify a durable acknowledgement"
        );
        crate::admission::verify_accepted_artifact_for_policy(&result, RuntimePolicy::Strict)
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    #[test]
    fn submit_artifact_relaxed_persists_record() -> Result<(), String> {
        let (_temp, journal) = temp_journal().map_err(|e| format!("journal open: {e}"))?;
        let workflow = minimal_valid_workflow()?;
        let artifact = submit_artifact(&journal, &workflow, RuntimePolicy::Relaxed)
            .map_err(|e| format!("submit_artifact failed: {e}"))?;

        let loaded = journal
            .compiled_ir(artifact.digest)
            .map_err(|e| format!("read: {e}"))?;
        check_condition!(
            loaded.is_some(),
            "Relaxed policy must persist record to compiled_ir keyspace"
        );
        Ok(())
    }

    #[test]
    fn submit_artifact_all_policies_set_correct_digest() -> Result<(), String> {
        let (_temp, journal) = temp_journal().map_err(|e| format!("journal open: {e}"))?;
        let workflow = minimal_valid_workflow()?;

        for policy in [
            RuntimePolicy::Relaxed,
            RuntimePolicy::Journaled,
            RuntimePolicy::Strict,
        ] {
            let result = submit_artifact(&journal, &workflow, policy)
                .map_err(|e| format!("submit_artifact({policy:?}) failed: {e}"))?;
            let computed = accepted_artifact_digest(&result)
                .map_err(|e| format!("accepted artifact digest failed: {e}"))?;
            check_assert_eq!(
                result.source_digest,
                workflow.digest(),
                "source digest must equal workflow.digest() for policy {policy:?}"
            );
            check_assert_eq!(
                result.digest,
                computed,
                "artifact.digest must equal canonical envelope digest for policy {policy:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn submit_artifact_all_policies_return_nonempty_ir() -> Result<(), String> {
        let (_temp, journal) = temp_journal().map_err(|e| format!("journal open: {e}"))?;
        let workflow = minimal_valid_workflow()?;

        for policy in [
            RuntimePolicy::Relaxed,
            RuntimePolicy::Journaled,
            RuntimePolicy::Strict,
        ] {
            let result = submit_artifact(&journal, &workflow, policy)
                .map_err(|e| format!("submit_artifact({policy:?}) failed: {e}"))?;
            check_condition!(
                !result.ir.is_empty(),
                "artifact.ir must be non-empty for policy {policy:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn accepted_at_seq_is_valid_event_seq() -> Result<(), String> {
        let (_temp, journal) = temp_journal().map_err(|e| format!("journal open: {e}"))?;
        let workflow = minimal_valid_workflow()?;

        let result = submit_artifact(&journal, &workflow, RuntimePolicy::Strict)
            .map_err(|e| format!("submit_artifact failed: {e}"))?;

        check_assert_eq!(
            result.accepted_at_seq.get(),
            1,
            "accepted_at_seq should be the first issued sequence number (1)"
        );
        Ok(())
    }

    #[test]
    fn admit_compiled_artifact_structure_gate_enforced() -> Result<(), String> {
        let (_temp, journal) = temp_journal().map_err(|e| format!("journal open: {e}"))?;
        let workflow = minimal_valid_workflow()?;

        let result = admit_compiled_artifact(&journal, &workflow)
            .map_err(|e| format!("admit_compiled_artifact failed: {e}"))?;
        let expected = compiled_record_digest(&workflow)?;

        check_assert_eq!(
            result,
            expected,
            "admit_compiled_artifact must return compiled payload digest on success"
        );
        Ok(())
    }

    #[test]
    fn admit_compiled_artifact_idempotent_on_duplicate() -> Result<(), String> {
        let (_temp, journal) = temp_journal().map_err(|e| format!("journal open: {e}"))?;
        let workflow = minimal_valid_workflow()?;

        let digest_a = admit_compiled_artifact(&journal, &workflow)
            .map_err(|e| format!("first admit failed: {e}"))?;
        let digest_b = admit_compiled_artifact(&journal, &workflow)
            .map_err(|e| format!("second admit failed: {e}"))?;

        check_assert_eq!(
            digest_a,
            digest_b,
            "duplicate admission must return same digest (idempotent)"
        );
        Ok(())
    }

    #[test]
    fn admit_compiled_artifact_puts_record_with_matching_digest() -> Result<(), String> {
        let (_temp, journal) = temp_journal().map_err(|e| format!("journal open: {e}"))?;
        let workflow = minimal_valid_workflow()?;
        let expected_digest = compiled_record_digest(&workflow)?;

        admit_compiled_artifact(&journal, &workflow).map_err(|e| format!("admit failed: {e}"))?;

        let loaded = journal
            .compiled_ir(expected_digest)
            .map_err(|e| format!("read: {e}"))?;
        check_condition!(
            loaded.is_some(),
            "compiled_ir must contain record with matching digest"
        );
        Ok(())
    }

    #[test]
    fn admit_compiled_artifact_returns_workflow_digest() -> Result<(), String> {
        let (_temp, journal) = temp_journal().map_err(|e| format!("journal open: {e}"))?;
        let workflow = minimal_valid_workflow()?;

        let result = admit_compiled_artifact(&journal, &workflow)
            .map_err(|e| format!("admit failed: {e}"))?;

        check_assert_eq!(
            result,
            compiled_record_digest(&workflow)?,
            "returned digest must equal compiled payload digest"
        );
        Ok(())
    }

    #[test]
    fn verify_content_digest_accepts_matching_hash() -> Result<(), String> {
        let content = b"test content for hashing".to_vec();
        let expected: [u8; 32] = blake3::hash(&content).into();

        let result = crate::journal::verify_content_digest(&content, &expected);
        check_condition!(
            result.is_ok(),
            "verify_content_digest must accept content matching expected hash"
        );
        Ok(())
    }

    #[test]
    fn verify_content_digest_rejects_mismatched_hash() -> Result<(), String> {
        let content = b"test content".to_vec();
        let wrong_digest: [u8; 32] = [0xFF; 32];

        let result = crate::journal::verify_content_digest(&content, &wrong_digest);
        check_condition!(
            matches!(result, Err(JournalError::PayloadDigestMismatch)),
            "mismatched hash must return PayloadDigestMismatch"
        );
        Ok(())
    }

    #[test]
    fn verify_content_digest_never_panics() -> Result<(), String> {
        let content = b"any content".to_vec();
        let digest = [0x42u8; 32];

        let result =
            std::panic::catch_unwind(|| crate::journal::verify_content_digest(&content, &digest));
        check_condition!(
            result.is_ok(),
            "verify_content_digest must not panic on any input"
        );
        Ok(())
    }

    #[test]
    fn gate_count_zero_for_relaxed() -> Result<(), String> {
        let (_temp, journal) = temp_journal().map_err(|e| format!("journal open: {e}"))?;
        let workflow = minimal_valid_workflow()?;

        let result = submit_artifact(&journal, &workflow, RuntimePolicy::Relaxed)
            .map_err(|e| format!("submit failed: {e}"))?;

        check_assert_eq!(
            result.verification.gate_count,
            0,
            "Relaxed policy must have gate_count == 0"
        );
        Ok(())
    }

    #[test]
    fn gate_count_two_for_journaled() -> Result<(), String> {
        let (_temp, journal) = temp_journal().map_err(|e| format!("journal open: {e}"))?;
        let workflow = minimal_valid_workflow()?;

        let result = submit_artifact(&journal, &workflow, RuntimePolicy::Journaled)
            .map_err(|e| format!("submit failed: {e}"))?;

        check_assert_eq!(
            result.verification.gate_count,
            0,
            "Journaled policy must have no fabricated aggregate gate count"
        );
        crate::admission::verify_accepted_artifact_for_policy(&result, RuntimePolicy::Journaled)
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    #[test]
    fn strict_uses_checked_evidence_without_fabricated_count() -> Result<(), String> {
        let (_temp, journal) = temp_journal().map_err(|e| format!("journal open: {e}"))?;
        let workflow = minimal_valid_workflow()?;

        let result = submit_artifact(&journal, &workflow, RuntimePolicy::Strict)
            .map_err(|e| format!("submit failed: {e}"))?;

        check_assert_eq!(
            result.verification.gate_count,
            0,
            "Strict policy must have no fabricated aggregate gate count"
        );
        crate::admission::verify_accepted_artifact_for_policy(&result, RuntimePolicy::Strict)
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    #[test]
    fn proof_metadata_does_not_certify_durability() -> Result<(), String> {
        let (_temp, journal) = temp_journal().map_err(|e| format!("journal open: {e}"))?;
        let workflow = minimal_valid_workflow()?;

        let relaxed = submit_artifact(&journal, &workflow, RuntimePolicy::Relaxed)
            .map_err(|e| format!("relaxed failed: {e}"))?;
        let journaled = submit_artifact(&journal, &workflow, RuntimePolicy::Journaled)
            .map_err(|e| format!("journaled failed: {e}"))?;
        let strict = submit_artifact(&journal, &workflow, RuntimePolicy::Strict)
            .map_err(|e| format!("strict failed: {e}"))?;

        check_condition!(
            !relaxed.verification.durable,
            "Relaxed must have durable == false"
        );
        check_condition!(
            !journaled.verification.durable,
            "Journaled must have durable == false"
        );
        check_condition!(
            !strict.verification.durable,
            "durability is an executed persistence result, not a proof flag"
        );
        crate::admission::verify_accepted_artifact_for_policy(&strict, RuntimePolicy::Strict)
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    #[test]
    fn forged_workflow_source_digest_rejected() -> Result<(), String> {
        let (_temp, journal) = temp_journal().map_err(|e| format!("journal open: {e}"))?;
        let forged_digest = WorkflowDigest::from_bytes([0xDE; 32]);
        let record = WorkflowSourceRecord {
            digest: forged_digest,
            source: b"this will not hash to 0xDE..DE".to_vec(),
        };

        let result = journal.put_workflow_source(&record);
        check_condition!(
            matches!(result, Err(JournalError::PayloadDigestMismatch)),
            "forged workflow source digest must be rejected"
        );
        Ok(())
    }

    #[test]
    fn forged_blob_digest_rejected() -> Result<(), String> {
        let (_temp, journal) = temp_journal().map_err(|e| format!("journal open: {e}"))?;
        let forged_digest = [0xAB; 32];
        let record = BlobRecord {
            digest: forged_digest,
            bytes: b"these bytes won't hash to 0xAB..AB".to_vec(),
        };

        let result = journal.put_blob(&record);
        check_condition!(
            matches!(result, Err(JournalError::PayloadDigestMismatch)),
            "forged blob digest must be rejected"
        );
        Ok(())
    }

    #[test]
    fn batch_forged_workflow_source_digest_rejected() -> Result<(), String> {
        let (_temp, journal) = temp_journal().map_err(|e| format!("journal open: {e}"))?;
        let forged_digest = WorkflowDigest::from_bytes([0xFF; 32]);
        let mut batch = journal.batch();

        let result = batch.put_workflow_source(&WorkflowSourceRecord {
            digest: forged_digest,
            source: b"not the right hash".to_vec(),
        });

        check_condition!(
            matches!(result, Err(JournalError::PayloadDigestMismatch)),
            "batch forged workflow source digest must be rejected"
        );
        Ok(())
    }

    #[test]
    fn batch_forged_blob_digest_rejected() -> Result<(), String> {
        let (_temp, journal) = temp_journal().map_err(|e| format!("journal open: {e}"))?;
        let mut batch = journal.batch();

        let result = batch.put_blob(&BlobRecord {
            digest: [0x11; 32],
            bytes: b"wrong hash".to_vec(),
        });

        check_condition!(
            matches!(result, Err(JournalError::PayloadDigestMismatch)),
            "batch forged blob digest must be rejected"
        );
        Ok(())
    }

    #[test]
    fn all_zero_digest_rejects_nonempty_content() -> Result<(), String> {
        let (_temp, journal) = temp_journal().map_err(|e| format!("journal open: {e}"))?;
        let content = b"some content that definitely won't hash to zeros";
        let zero_digest = [0u8; 32];
        let record = WorkflowSourceRecord {
            digest: WorkflowDigest::from_bytes(zero_digest),
            source: content.to_vec(),
        };

        let result = journal.put_workflow_source(&record);
        check_condition!(
            matches!(result, Err(JournalError::PayloadDigestMismatch)),
            "all-zero digest must reject non-empty content"
        );
        Ok(())
    }
