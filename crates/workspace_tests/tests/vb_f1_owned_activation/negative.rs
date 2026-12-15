use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use super::support::{Case, TestResult, assert_pristine, config, runtime};
use vb_core::{RunId, RuntimePolicy, WorkflowDigest};
use vb_runtime::RuntimeError;
use vb_runtime::journal::StorageRuntimeJournal;
use vb_runtime::shard::ShardCommand;

#[test]
fn wrong_source_run_and_header_are_rejected_without_publication() -> TestResult {
    let case = Case::new(false, RuntimePolicy::Strict)?;
    let journal = case.open()?;
    let runtime = case.runtime(journal.clone(), 10)?;
    ensure!(matches!(
        runtime.activate_owned_submission(case.run, WorkflowDigest::from_bytes([7; 32])),
        Err(RuntimeError::RunNotFound)
    ))?;
    ensure!(matches!(
        runtime.activate_owned_submission(RunId::new(18), case.source.digest),
        Err(RuntimeError::RunNotFound)
    ))?;
    assert_pristine(&case, &journal)?;
    let mut header = super::support::header(case.run, &case.workflow)?;
    header.compiled_digest = WorkflowDigest::from_bytes([8; 32]);
    journal.put_run_header(&header)?;
    ensure!(
        matches!(runtime.activate_owned_submission(case.run, case.source.digest),
        Err(RuntimeError::StorageJournalAppend { source })
        if matches!(*source, vb_storage::JournalError::OwnedInputs(vb_storage::OwnedInputError::IdentityMismatch)))
    )?;
    try_assert_eq!(
        runtime.pending_boundary_snapshot(8).command_queue_depth(),
        0
    )?;
    ensure!(matches!(
        runtime.inspect_run_state(case.run),
        Err(RuntimeError::RunNotFound)
    ))?;
    Ok(())
}

#[test]
fn duplicate_queued_activation_cannot_replace_live_actor_state() -> TestResult {
    let case = Case::new(false, RuntimePolicy::Strict)?;
    let journal = case.open()?;
    let mut runtime = case.runtime(journal.clone(), 10)?;
    runtime.activate_owned_submission(case.run, case.source.digest)?;
    runtime.activate_owned_submission(case.run, case.source.digest)?;
    ensure!(runtime.tick_all()?)?;
    let before = runtime.inspect_run_state(case.run)?.clone();
    let events = journal.events_for_run_full(case.run)?;
    ensure!(matches!(
        runtime.tick_all(),
        Err(RuntimeError::RunAlreadyExists)
    ))?;
    try_assert_eq!(runtime.inspect_run_state(case.run)?, &before)?;
    try_assert_eq!(journal.events_for_run_full(case.run)?, events)?;
    ensure!(matches!(
        runtime.activate_owned_submission(case.run, case.source.digest),
        Err(RuntimeError::RunAlreadyExists)
    ))?;
    Ok(())
}

#[test]
fn source_advancement_between_enqueue_and_shard_processing_is_revalidated() -> TestResult {
    let case = Case::new(false, RuntimePolicy::Strict)?;
    let journal = case.open()?;
    let mut runtime = case.runtime(journal.clone(), 10)?;
    runtime.activate_owned_submission(case.run, case.source.digest)?;

    let mut tick_runtime = case.runtime(journal.clone(), 10)?;
    tick_runtime.activate_owned_submission(case.run, case.source.digest)?;
    ensure!(tick_runtime.tick_all()?)?;

    let before = journal.events_for_run_full(case.run)?;
    ensure!(
        before.len() > 5,
        "expected > 5 events, got {}",
        before.len()
    )?;

    let result = runtime.tick_all();
    let error = match result {
        Err(e) => e,
        Ok(_) => return Err("advanced journal source was accepted".into()),
    };

    ensure!(
        matches!(error, RuntimeError::StorageJournalAppend { ref source }
            if matches!(source.as_ref(), vb_storage::JournalError::TooManyEvents { .. })),
        "unexpected source-advancement error: {error:?}"
    )?;
    try_assert_eq!(journal.events_for_run_full(case.run)?, before)?;
    ensure!(matches!(
        runtime.inspect_run_state(case.run),
        Err(RuntimeError::RunNotFound)
    ))?;
    Ok(())
}

#[test]
fn queue_full_leaves_pristine_submission_retryable() -> TestResult {
    let case = Case::new(false, RuntimePolicy::Strict)?;
    let journal = case.open()?;
    let adapter = StorageRuntimeJournal::shared_strict(journal.clone());
    let mut runtime = runtime(adapter, config(12, 1, 8))?;
    runtime.inspect_run(RunId::new(999), 1)?;
    ensure!(matches!(
        runtime.activate_owned_submission(case.run, case.source.digest),
        Err(RuntimeError::QueueFull)
    ))?;
    assert_pristine(&case, &journal)?;
    ensure!(runtime.tick_all()?)?;
    runtime.activate_owned_submission(case.run, case.source.digest)?;
    ensure!(runtime.tick_all()?)?;
    super::evidence::terminal_output(&case, &journal, vb_core::SlotValue::List(case.root))?;
    Ok(())
}

#[test]
fn zero_active_capacity_refuses_without_sequence_or_frame_publication() -> TestResult {
    let case = Case::new(false, RuntimePolicy::Strict)?;
    let journal = case.open()?;
    let adapter = StorageRuntimeJournal::shared_strict(journal.clone());
    let runtime = runtime(adapter, config(10, 8, 0))?;
    ensure!(matches!(
        runtime.activate_owned_submission(case.run, case.source.digest),
        Err(RuntimeError::ActiveRunCapacityExceeded { capacity: 0 })
    ))?;
    assert_pristine(&case, &journal)?;
    try_assert_eq!(runtime.pending_boundary_snapshot(8).active_run_count(), 0)?;
    try_assert_eq!(
        runtime.pending_boundary_snapshot(8).command_queue_depth(),
        0
    )?;
    Ok(())
}

#[test]
fn forged_public_command_must_revalidate_the_same_owned_authority() -> TestResult {
    let case = Case::new(false, RuntimePolicy::Strict)?;
    let journal = case.open()?;
    let adapter = StorageRuntimeJournal::shared_strict(journal.clone());
    let shard = vb_runtime::shard::Shard::new_with_journal(config(10, 8, 8), adapter)?;
    let before = journal.events_for_run_full(case.run)?;
    ensure!(matches!(
        shard.enqueue(ShardCommand::ActivateOwnedSubmission {
            run: case.run,
            expected_source_digest: WorkflowDigest::from_bytes([7; 32]),
        }),
        Err(RuntimeError::RunNotFound)
    ))?;
    try_assert_eq!(shard.command_queue_pending_for(case.run), 0)?;
    try_assert_eq!(shard.active_run_count(), 0)?;
    try_assert_eq!(journal.events_for_run_full(case.run)?, before)?;
    assert_pristine(&case, &journal)?;
    Ok(())
}

#[test]
fn actual_full_capacity_is_rechecked_at_processing_then_submission_can_retry() -> TestResult {
    let case = Case::new(false, RuntimePolicy::Strict)?;
    let journal = case.open()?;
    let second = RunId::new(18);
    super::support::additional_run(&case, &journal, second)?;
    let adapter = StorageRuntimeJournal::shared_strict(journal.clone());
    let mut runtime = runtime(adapter, config(10, 8, 1))?;
    runtime.activate_owned_submission(case.run, case.source.digest)?;
    runtime.activate_owned_submission(second, case.source.digest)?;
    ensure!(runtime.tick_all()?)?;
    let pending = journal.events_for_run_full(second)?;
    try_assert_eq!(pending.len(), 4)?;
    ensure!(matches!(
        runtime.tick_all(),
        Err(RuntimeError::ActiveRunCapacityExceeded { capacity: 1 })
    ))?;
    try_assert_eq!(journal.events_for_run_full(second)?, pending)?;
    ensure!(matches!(
        runtime.inspect_run_state(second),
        Err(RuntimeError::RunNotFound)
    ))?;
    runtime.kill_run(case.run)?;
    ensure!(runtime.tick_all()?)?;
    runtime.activate_owned_submission(second, case.source.digest)?;
    ensure!(runtime.tick_all()?)?;
    let state = runtime.inspect_run_state(second)?;
    try_assert_eq!(state.frame.run_id(), second)?;
    try_assert_eq!(
        state.frame.read_slot(case.input)?,
        &vb_core::SlotValue::List(case.root)
    )?;
    try_assert_eq!(state.store.list(case.root)?, super::arenas::VALUES)?;
    Ok(())
}
