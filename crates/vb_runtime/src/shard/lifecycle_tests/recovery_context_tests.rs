#[cfg(not(kani))]
#[path = "recovered_timer_ownership.rs"]
mod recovered_timer_ownership;

fn recovery_context_test_shard() -> Result<crate::shard::Shard, proptest::test_runner::TestCaseError>
{
    let config = crate::shard::ShardConfig {
        command_queue_capacity: 64,
        trace_capacity: 64,
        step_budget_per_tick: 4,
        max_active_runs: 8,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    Ok(crate::shard::Shard::new(config)?)
}

#[test]
fn recover_rejects_malformed_command() -> proptest::test_runner::TestCaseResult {
    let workflow = honest_digest_workflow(vb_core::CompiledWorkflow::try_from_parts(
        crash_lab_minimal_parts(vb_core::WorkflowDigest::from_bytes([0; 32])),
    )?)
    .map_err(proptest::test_runner::TestCaseError::fail)?;
    let mut artifact = vb_storage::admission::prepare_compiled_artifact(
        &workflow,
        vb_core::RuntimePolicy::Relaxed,
        &[action_recovery_test_contract()
            .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?],
    )?;
    proptest::prop_assert_eq!(
        vb_storage::admission::verify_accepted_artifact(&artifact)?.digest(),
        workflow.digest()
    );
    artifact.ir.clear();
    artifact.digest = vb_storage::admission::accepted_artifact_digest(&artifact)?;
    artifact.verification.digest = artifact.digest;
    let artifact_digest = artifact.digest;
    let mut shard = crate::shard::Shard::new_with_journal_and_artifact_store(
        small_config(),
        std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new()),
        action_recovery_artifact_store(artifact),
    )?;

    let frame = vb_core::frame::RunFrame::new(
        vb_core::ids::RunId::new(1),
        vb_core::ids::StepIdx::new(0),
        workflow.node_count(),
        workflow.slot_count(),
    )?;

    let command = crate::shard::types::RecoverRunCommand::new(
        vb_core::ids::RunId::new(1),
        frame,
        artifact_digest,
        workflow.digest(),
        vb_storage::EventSeq::new(1),
        crate::primitives::collect::CollectStates::new(),
        crate::recovery::RecoveredRunBoundary::none(),
    );

    let result = shard.handle_recover(command);
    proptest::prop_assert_eq!(
        result,
        Err(crate::RuntimeError::Recovery {
            error: vb_storage::JournalError::PostcardDecodeFailed(
                postcard::Error::DeserializeUnexpectedEnd,
            )
            .to_string(),
        })
    );
    assert_submit_pair_refused(&shard, vb_core::RunId::new(1));
    Ok(())
}

#[test]
fn recover_seeds_nonzero_journal_sequence() -> proptest::test_runner::TestCaseResult {
    let mut shard = recovery_context_test_shard()?;

    let run = vb_core::ids::RunId::new(42);
    let seq = vb_storage::EventSeq::new(100);
    let result = shard.seed_journal_sequence(run, seq);
    proptest::prop_assert_eq!(result, Ok(()), "seeding a journal sequence must succeed");
    Ok(())
}

#[test]
fn recover_handles_pending_action_boundary() -> proptest::test_runner::TestCaseResult {
    let run = vb_core::ids::RunId::new(1);
    let ticket = vb_core::action::ActionTicket {
        run,
        step: vb_core::ids::StepIdx::new(0),
        seq: vb_core::ids::SeqNo::new(1),
        action: vb_core::ids::ActionId::new(0),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: 0,
        capacity: 1,
        fencing_token: 0,
    };

    let mut shard = recovery_context_test_shard()?;

    let result = shard.reinject_pending_action(run, ticket);
    proptest::prop_assert_eq!(
        result,
        Err(crate::RuntimeError::RunNotFound),
        "reinject for non-existent run must fail"
    );
    Ok(())
}

#[test]
fn recover_handles_open_ask_boundary() {
    assert_eq!(
        crate::recovery::RecoveredRunBoundary::none().kind(),
        crate::recovery::RecoveredRunBoundaryKind::None
    );
}
