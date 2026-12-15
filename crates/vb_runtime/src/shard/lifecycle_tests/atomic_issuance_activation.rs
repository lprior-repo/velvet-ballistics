#[test]
fn atomic_issued_owned_submission_activates_from_persisted_authority_after_reopen()
-> proptest::test_runner::TestCaseResult {
    let directory = tempfile::tempdir()?;
    let workflow = honest_digest_workflow(
        two_slot_workflow()
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("workflow"))?,
    )
    .map_err(proptest::test_runner::TestCaseError::fail)?;
    let policy = vb_core::RuntimePolicy::Strict;
    let artifact = vb_storage::admission::prepare_compiled_artifact(&workflow, policy, &[])?;
    proptest::prop_assert_eq!(artifact.accepted_at_seq.get(), 0);
    let prepared_digest = artifact.digest;
    let source = b"issued owned activation".to_vec();
    let source_digest = WorkflowDigest::from_bytes(blake3::hash(&source).into());
    let run = RunId::new(91_005);
    let checkpoint =
        vb_core::value_store::ValueStore::with_max_slots(workflow.resource_contract().max_slots)
            .checkpoint_v1();
    let bundle = vb_core::root_bundle::OwnedRootBundle::new(Box::default(), checkpoint, &workflow)?;
    let inputs = vb_storage::OwnedRunInputsRecordV1::new(
        run,
        artifact.digest,
        source_digest,
        &bundle,
        &workflow,
    )?;
    let now = u64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis(),
    )?;
    let submission = vb_storage::RunSubmission::owned(
        vb_storage::WorkflowSourceRecord {
            source,
            digest: source_digest,
        },
        artifact,
        inputs,
        vb_storage::RunHeaderRecord {
            run,
            workflow_id: vb_core::WorkflowId::new(0),
            compiled_digest: workflow.digest(),
            status: 0,
            accepted_at_ms: now,
        },
    )?;
    {
        let journal = vb_storage::FjallJournal::open(directory.path(), None)?;
        journal.commit_run_submission(&submission, policy)?;
    }
    let journal = std::sync::Arc::new(vb_storage::FjallJournal::open(directory.path(), None)?);
    let events = journal.events_for_run(run)?;
    let issued_digest = match events
        .get(1)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("admission"))?
    {
        vb_storage::JournalEvent::RunAdmissionBudget {
            artifact_digest,
            input_digest: vb_storage::RunInputBinding::Digest(_),
            policy_pin: vb_storage::RunPolicyPin::Pinned(_),
            ..
        } => *artifact_digest,
        _ => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "missing current authority",
            ));
        }
    };
    proptest::prop_assert_ne!(issued_digest, prepared_digest);
    let artifact: vb_storage::AcceptedArtifact = postcard::from_bytes(
        &journal
            .compiled_ir(issued_digest)?
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("artifact"))?
            .ir,
    )?;
    proptest::prop_assert_eq!(artifact.accepted_at_seq.get(), 1);
    let mut config = small_config();
    config.policy = policy;
    config.max_active_runs = 1;
    let mut shard = Shard::new_with_journal_and_artifact_store(
        config,
        crate::journal::StorageRuntimeJournal::shared_strict(journal.clone()),
        crate::admission::StorageArtifactStore::shared(journal.clone()),
    )?;
    shard.enqueue(ShardCommand::ActivateOwnedSubmission {
        run,
        expected_source_digest: source_digest,
    })?;
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 0);
    let after = journal.events_for_run(run)?;
    proptest::prop_assert_eq!(after.get(..4), events.get(..4));
    proptest::prop_assert!(after.len() > events.len());
    Ok(())
}
