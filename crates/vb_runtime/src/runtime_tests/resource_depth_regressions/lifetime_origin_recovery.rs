#[derive(Clone, Copy)]
enum OriginMutation {
    Duplicate,
    Late,
}

fn mutate_origin_prefix(
    journal: &vb_storage::FjallJournal,
    run: vb_core::RunId,
    now: u64,
    mutation: OriginMutation,
) -> Result<(), String> {
    match mutation {
        OriginMutation::Late => journal
            .append_strict(&vb_storage::JournalEvent::RunFailedEvent {
                run,
                seq: vb_storage::EventSeq::new(4),
                attempt: 1,
            })
            .and_then(|()| {
                journal.append_strict(&vb_storage::JournalEvent::RunBudgetOriginEvent {
                    run,
                    seq: vb_storage::EventSeq::new(5),
                    started_millis: now,
                })
            })
            .map_err(|error| error.to_string()),
        OriginMutation::Duplicate => journal
            .append_strict(&vb_storage::JournalEvent::RunBudgetOriginEvent {
                run,
                seq: vb_storage::EventSeq::new(4),
                started_millis: now,
            })
            .map_err(|error| error.to_string()),
    }
}

fn raw_run_rows(
    journal: &vb_storage::FjallJournal,
    run: vb_core::RunId,
    last_seq: u64,
) -> Result<Vec<Vec<u8>>, String> {
    (0..=last_seq)
        .map(|seq| {
            journal
                .get_event_bytes(run, vb_storage::EventSeq::new(seq))
                .map_err(|error| error.to_string())?
                .ok_or_else(|| format!("event row {seq} is missing"))
        })
        .collect()
}

fn expected_origin_error(mutation: OriginMutation) -> &'static str {
    match mutation {
        OriginMutation::Duplicate | OriginMutation::Late => "budget_origin_invalid",
    }
}

fn missing_origin_journal_for_run(
    run: vb_core::RunId,
    now: u64,
) -> Result<(tempfile::TempDir, Arc<vb_storage::FjallJournal>), proptest::test_runner::TestCaseError>
{
    let workflow = owned_waiting_workflow(
        now.checked_add(60_000)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("deadline overflow"))?,
    )
    .map_err(proptest::test_runner::TestCaseError::fail)?;
    let source_bytes = b"missing-origin workflow source".to_vec();
    let source_digest =
        vb_core::WorkflowDigest::from_bytes(*blake3::hash(&source_bytes).as_bytes());
    let artifact =
        vb_storage::admission::prepare_compiled_artifact(&workflow, RuntimePolicy::Relaxed, &[])?;
    let policy_digest = artifact.policy_digest;
    let input = vb_storage::RunInputsRecord::new(
        run,
        artifact.digest,
        source_digest,
        &workflow,
        Box::default(),
    )?;
    let input_digest = input.input_digest();
    let submission = vb_storage::RunSubmission::new(
        vb_storage::WorkflowSourceRecord {
            digest: source_digest,
            source: source_bytes,
        },
        artifact,
        input,
        vb_storage::RunHeaderRecord {
            run,
            workflow_id: vb_core::WorkflowId::new(0),
            compiled_digest: workflow.digest(),
            status: 0,
            accepted_at_ms: now,
        },
    )?;
    let directory = tempfile::tempdir()?;
    let journal = Arc::new(vb_storage::FjallJournal::open(directory.path(), None)?);
    journal.commit_run_submission(&submission, RuntimePolicy::Relaxed)?;
    let issued_inputs = journal
        .run_inputs(run)?
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("issued inputs missing"))?;
    let artifact_digest = issued_inputs.artifact_digest();
    proptest::prop_assert_eq!(issued_inputs.input_digest(), input_digest);
    journal.append_strict(&vb_storage::JournalEvent::RunAccepted {
        run,
        seq: vb_storage::EventSeq::new(0),
        workflow: workflow.digest(),
    })?;
    journal.append_strict(&vb_storage::JournalEvent::RunAdmissionBudget {
        run,
        seq: vb_storage::EventSeq::new(1),
        artifact_digest,
        input_digest: vb_storage::RunInputBinding::Digest(input_digest),
        policy_pin: vb_storage::RunPolicyPin::Pinned(policy_digest),
        granted_capabilities: CapabilitySet::empty(),
        policy: RuntimePolicy::Relaxed,
        budget: vb_core::AggregateResourceBudget::from_workflow(&workflow)?,
    })?;
    Ok((directory, journal))
}

fn relaxed_runtime_for_journal(
    journal: Arc<vb_storage::FjallJournal>,
) -> Result<Runtime, proptest::test_runner::TestCaseError> {
    Ok(Runtime::new(
        NonZeroUsize::new(1)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("one shard"))?,
        ShardConfig {
            policy: RuntimePolicy::Relaxed,
            ..ShardConfig::default()
        },
        crate::journal::StorageRuntimeJournal::shared_strict(journal),
    )?)
}

fn assert_public_origin_refusal(
    mutation: OriginMutation,
    expected_reason: &'static str,
) -> proptest::test_runner::TestCaseResult {
    let now = crate::shard::helpers::wall_clock_millis_since_epoch()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("clock unavailable"))?;
    let run = vb_core::RunId::new(920);
    let (directory, journal, _) =
        owned_journal_for_run(run, now).map_err(proptest::test_runner::TestCaseError::fail)?;
    mutate_origin_prefix(journal.as_ref(), run, now, mutation)
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let last_seq = match mutation {
        OriginMutation::Duplicate => 4,
        OriginMutation::Late => 5,
    };
    let raw_before = raw_run_rows(journal.as_ref(), run, last_seq)
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    drop(journal);
    let reopened = Arc::new(vb_storage::FjallJournal::open(directory.path(), None)?);
    let _restore_clock = RestoreOriginClock;
    let recovery_clock = match expected_reason {
        "budget_origin_future" => now
            .checked_sub(1)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("clock underflow"))?,
        "run_lifetime_expired" => now
            .checked_add(31 * 24 * 60 * 60 * 1_000)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expired clock overflow"))?,
        _ => now,
    };
    if expected_reason != "recovery error" {
        crate::shard::helpers::timer::install_wall_clock_millis_for_test(recovery_clock);
    }
    let runtime = strict_runtime_for_owned_journal(Arc::clone(&reopened))?;
    let pending = runtime.pending_boundary_snapshot(8);
    let result = runtime.recover_product(run);
    match expected_reason {
        "recovery error" => proptest::prop_assert!(
            matches!(result, Err(RuntimeError::Recovery { .. })),
            "assertion failed: {}",
            stringify!(matches!(result, Err(RuntimeError::Recovery { .. })))
        ),
        reason => proptest::prop_assert!(
            matches!(
                &result,
                Err(RuntimeError::RecoveryCannotResume { reason: found }) if found == reason
            ),
            "unexpected origin recovery outcome: {result:?}"
        ),
    }
    proptest::prop_assert_eq!(&runtime.pending_boundary_snapshot(8), &pending);
    proptest::prop_assert!(
        matches!(
            runtime.snapshot_run(run, 1),
            Ok(crate::shard::InspectResponse::NotFound { run: found, .. }) if found == run
        ),
        "assertion failed: {}",
        stringify!(matches!(
            runtime.snapshot_run(run, 1),
            Ok(crate::shard::InspectResponse::NotFound { run: found, .. }) if found == run
        ))
    );
    proptest::prop_assert_eq!(
        &raw_run_rows(reopened.as_ref(), run, last_seq)
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        &raw_before
    );
    let Err(expected) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "invalid origin produced a recovery product",
        ));
    };
    proptest::prop_assert_eq!(runtime.recover_and_resume(run), Err(expected));
    proptest::prop_assert_eq!(runtime.pending_boundary_snapshot(8), pending);
    proptest::prop_assert_eq!(
        raw_run_rows(reopened.as_ref(), run, last_seq)
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        raw_before
    );
    Ok(())
}
