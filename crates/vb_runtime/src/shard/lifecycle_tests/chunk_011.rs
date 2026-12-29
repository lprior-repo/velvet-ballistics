use crate::journal::StorageRuntimeJournal;
use vb_storage::EventSeq;
use vb_storage::FjallJournal;

fn compat_gate_temp_journal()
-> Result<(tempfile::TempDir, std::sync::Arc<FjallJournal>), proptest::test_runner::TestCaseError> {
    let base = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target");
    std::fs::create_dir_all(&base)?;
    let dir = tempfile::Builder::new()
        .prefix("vb-runtime-compat-gate-")
        .tempdir_in(base)?;
    let journal = FjallJournal::open(dir.path(), None)?;
    Ok((dir, std::sync::Arc::new(journal)))
}

fn compat_gate_journal_replay_only(
    journal: &FjallJournal,
    run: RunId,
    seq: EventSeq,
) -> proptest::test_runner::TestCaseResult {
    let decision = vb_storage::compat::gate_admission(
        journal,
        run,
        seq,
        vb_storage::compat::wire_version_inputs(
            vb_storage::compat::CompatBoundary::IrVersion,
            1,
            2,
            false,
            true,
        ),
        [1u8; 32],
        [2u8; 32],
    )?;
    proptest::prop_assert_eq!(
        decision.class,
        vb_storage::compat::CompatibilityClass::ReplayOnly
    );
    Ok(())
}

fn compat_gate_blocked_error(run: RunId) -> RuntimeError {
    RuntimeError::CompatGateBlocked {
        run,
        source: vb_storage::compat::CompatError::ReplayOnlyLiveEffect {
            boundary: vb_storage::compat::CompatBoundary::IrVersion,
        },
    }
}

fn compat_gate_workflow(
    shard: &mut Shard,
) -> Result<vb_core::CompiledWorkflow, proptest::test_runner::TestCaseError> {
    use proptest::test_runner::TestCaseError;
    let workflow = suspended_workflow()
        .ok_or_else(|| TestCaseError::fail("missing suspended workflow fixture"))?;
    let workflow = honest_digest_workflow(workflow).map_err(TestCaseError::fail)?;
    let journal = crate::journal::RuntimeJournal::storage_journal(shard.journal.as_ref())
        .ok_or_else(|| TestCaseError::fail("compatibility fixture requires Fjall journal"))?;
    shard.policy = vb_core::policy::RuntimePolicy::Journaled;
    vb_storage::submit_artifact_with_contracts(
        &journal,
        &workflow,
        shard.policy,
        &strict_submit_contracts(),
    )?;
    shard.artifact_store = crate::admission::StorageArtifactStore::shared(journal);
    Ok(workflow)
}

fn compat_gate_submit_suspended(
    shard: &mut Shard,
    run: RunId,
) -> proptest::test_runner::TestCaseResult {
    let workflow = compat_gate_workflow(shard)?;
    shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
        run,
        workflow,
        caps: strict_submit_caps(),
        action_contracts: strict_submit_contracts(),
        inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
    })?;
    Ok(())
}

// A stored prefix reserves the run ID. Publish the compatibility decision
// between actual admission and the first drive, while the run is Initial.
fn compat_gate_before_first_drive(
    shard: &mut Shard,
    journal: &FjallJournal,
    run: RunId,
) -> proptest::test_runner::TestCaseResult {
    let workflow = compat_gate_workflow(shard)?;
    shard.admit_compiled_submission(
        run,
        workflow,
        &[(SlotIdx::ZERO, SlotValue::I64(0))],
        strict_submit_caps(),
        &strict_submit_contracts(),
    )?;
    let seq = shard
        .journal_seq_get(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing admission sequence"))?;
    compat_gate_journal_replay_only(journal, run, seq)?;
    let next = compat_gate_next_seq(shard, run)?;
    proptest::prop_assert_eq!(next, EventSeq::new(5));
    Ok(())
}

fn compat_gate_next_seq(
    shard: &mut Shard,
    run: RunId,
) -> Result<EventSeq, proptest::test_runner::TestCaseError> {
    let seq = shard
        .journal_seq_get(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing journal sequence"))?;
    let next =
        seq.get().checked_add(1).map(EventSeq::new).ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("journal sequence exhausted")
        })?;
    shard.seed_journal_sequence(run, next)?;
    Ok(next)
}

#[test]
fn compat_gate_blocks_submit_with_journaled_replay_only_decision()
-> proptest::test_runner::TestCaseResult {
    let (_temp, journal) = compat_gate_temp_journal()?;
    let run = RunId::new(91_001);
    let shared = StorageRuntimeJournal::shared_journaled(journal.clone());
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    compat_gate_before_first_drive(&mut shard, &journal, run)?;
    proptest::prop_assert_eq!(shard.tick(), Err(compat_gate_blocked_error(run)));
    proptest::prop_assert_eq!(
        shard.runtime_state_get(run),
        Some(super::super::RuntimeState::Initial)
    );
    let events = journal.events_for_run(run)?;
    proptest::prop_assert_eq!(events.len(), 5);
    Ok(())
}

#[test]
fn queued_resume_preserves_initial_state_after_compatibility_gate_blocks_start()
-> proptest::test_runner::TestCaseResult {
    let (_temp, journal) = compat_gate_temp_journal()?;
    let run = RunId::new(91_005);
    let shared = StorageRuntimeJournal::shared_journaled(journal.clone());
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    compat_gate_before_first_drive(&mut shard, &journal, run)?;
    proptest::prop_assert_eq!(shard.tick(), Err(compat_gate_blocked_error(run)));
    proptest::prop_assert_eq!(
        shard.runtime_state_get(run),
        Some(super::super::RuntimeState::Initial)
    );
    proptest::prop_assert!(shard.run_state_contains(run));

    let events_before = journal.events_for_run(run)?;
    let counters_before = shard.counters().snapshot();
    let pending_actions_before = shard.pending_action_clone();
    let pending_timers_before = shard.pending_timer_count();
    let frame_before = shard
        .run_state_get(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("blocked run remains active"))?
        .frame
        .clone();
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Resume { run }), Ok(()));

    let error = shard
        .tick()
        .err()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("initial run must not resume"))?;
    proptest::prop_assert_eq!(
        &error,
        &RuntimeError::NotResumable {
            run,
            current_state: super::super::RuntimeState::Initial,
        }
    );
    proptest::prop_assert_ne!(
        &error,
        &RuntimeError::NotResumable {
            run: RunId::new(91_006),
            current_state: super::super::RuntimeState::Initial,
        }
    );
    proptest::prop_assert_ne!(
        &error,
        &RuntimeError::NotResumable {
            run,
            current_state: super::super::RuntimeState::Running,
        }
    );
    proptest::prop_assert_eq!(
        error.diagnostic_code(),
        RuntimeError::UNSUPPORTED_OPERATION_CODE
    );
    proptest::prop_assert_eq!(error.symbolic_code().as_str(), "UNSUPPORTED_OPERATION");
    proptest::prop_assert_eq!(error.runtime_code(), None);
    proptest::prop_assert_eq!(
        error.to_string(),
        format!("run {run:?} cannot resume from state Initial")
    );
    proptest::prop_assert_eq!(
        shard.runtime_state_get(run),
        Some(super::super::RuntimeState::Initial)
    );
    proptest::prop_assert!(shard.run_state_contains(run));
    proptest::prop_assert_eq!(
        shard.run_state_get(run).map(|state| &state.frame),
        Some(&frame_before)
    );
    proptest::prop_assert_eq!(shard.pending_action_clone(), pending_actions_before);
    proptest::prop_assert_eq!(shard.pending_timer_count(), pending_timers_before);
    proptest::prop_assert_eq!(journal.events_for_run(run)?, events_before);
    proptest::prop_assert_eq!(shard.counters().snapshot(), counters_before);
    Ok(())
}

#[test]
fn compat_gate_blocks_resume_with_journaled_replay_only_decision()
-> proptest::test_runner::TestCaseResult {
    let (_temp, journal) = compat_gate_temp_journal()?;
    let run = RunId::new(91_002);
    let shared = StorageRuntimeJournal::shared_journaled(journal.clone());
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    compat_gate_submit_suspended(&mut shard, run)?;
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(
        shard.runtime_state_get(run),
        Some(super::super::RuntimeState::Resumable)
    );
    let Some(seq) = shard.journal_seq_get(run) else {
        proptest::prop_assert_eq!(None::<()>, Some(()), "run must hold a journal sequence");
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    compat_gate_journal_replay_only(&journal, run, seq)?;
    let next = compat_gate_next_seq(&mut shard, run)?;
    proptest::prop_assert_eq!(shard.journal_seq_get(run), Some(next));
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Resume { run }), Ok(()));
    proptest::prop_assert_eq!(shard.tick(), Err(compat_gate_blocked_error(run)));
    proptest::prop_assert_eq!(
        shard.runtime_state_get(run),
        Some(super::super::RuntimeState::Resumable)
    );
    Ok(())
}

#[test]
fn compat_gate_allows_continuation_after_journaled_decision()
-> proptest::test_runner::TestCaseResult {
    let (_temp, journal) = compat_gate_temp_journal()?;
    let run = RunId::new(91_003);
    let shared = StorageRuntimeJournal::shared_journaled(journal.clone());
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    compat_gate_submit_suspended(&mut shard, run)?;
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    let Some(seq) = shard.journal_seq_get(run) else {
        proptest::prop_assert_eq!(None::<()>, Some(()), "run must hold a journal sequence");
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    compat_gate_journal_replay_only(&journal, run, seq)?;
    let next = compat_gate_next_seq(&mut shard, run)?;
    proptest::prop_assert_eq!(shard.journal_seq_get(run), Some(next));
    let ticket = pending_ticket(&shard, run, StepIdx::ZERO, 1)?;
    let output = ActionOutputReady {
        output_slot: SlotIdx::ZERO,
        value: SlotValue::I64(7),
        taint: Taint::Clean,
        encoded_len: 2,
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionCompleted { ticket, output }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.run_state_get(run), None);
    Ok(())
}

#[test]
fn compat_gate_passes_submit_with_no_journaled_decision() -> proptest::test_runner::TestCaseResult {
    let (_temp, journal) = compat_gate_temp_journal()?;
    let run = RunId::new(91_004);
    let shared = StorageRuntimeJournal::shared_journaled(journal.clone());
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    compat_gate_submit_suspended(&mut shard, run)?;
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(
        shard.runtime_state_get(run),
        Some(super::super::RuntimeState::Resumable)
    );
    Ok(())
}

#[test]
fn compat_gate_prefix_reserves_run_before_submission() -> proptest::test_runner::TestCaseResult {
    let (_temp, journal) = compat_gate_temp_journal()?;
    let run = RunId::new(91_007);
    compat_gate_journal_replay_only(&journal, run, EventSeq::ZERO)?;
    let before = journal.events_for_run(run)?;
    let shared = StorageRuntimeJournal::shared_journaled(journal.clone());
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    shard.seed_journal_sequence(run, EventSeq::new(1))?;
    compat_gate_submit_suspended(&mut shard, run)?;
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::RunAlreadyExists));
    proptest::prop_assert_eq!(journal.events_for_run(run)?, before);
    proptest::prop_assert!(!shard.run_state_contains(run));
    Ok(())
}
