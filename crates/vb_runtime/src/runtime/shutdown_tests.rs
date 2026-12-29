#[path = "shutdown_fixtures.rs"]
mod fixtures;
use crate::RuntimeError;
use fixtures::*;
use vb_core::RunId;
use vb_storage::{EventSeq, JournalEvent};

#[test]
fn failed_shutdown_preserves_actual_pending_timer_authority()
-> proptest::test_runner::TestCaseResult {
    let (_dir, journal, queue) =
        storage().map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let mut runtime = runtime(&journal, &queue)?;
    let run = RunId::new(700);
    let workflow = waiting_workflow()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    accept_workflow(&journal, &workflow, &[])
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    runtime.submit_direct(run, workflow)?;
    proptest::prop_assert!(runtime.tick_all()?);
    let before = runtime.pending_boundary_snapshot(64);
    proptest::prop_assert_eq!(before.active_run_count(), 1);
    proptest::prop_assert_eq!(before.pending_timer_count(), 1);
    let durable = journal.events_for_run(run)?;
    let first_queued_seq = match durable.last() {
        Some(event) => event
            .seq()
            .get()
            .checked_add(1)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("sequence overflow"))?,
        None => 0,
    };
    journal.append_journaled(&JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(first_queued_seq),
        workflow: vb_core::WorkflowDigest::from_bytes([99; 32]),
    })?;
    let failure = match runtime.shutdown_graceful() {
        Err(failure) => failure,
        Ok(_) => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "conflicting durable event must fail",
            ));
        }
    };
    proptest::prop_assert_eq!(failure.phase(), super::ShutdownPhase::JournalDrain);
    proptest::prop_assert_eq!(failure.completed_shards(), 1);
    proptest::prop_assert_eq!(failure.remaining(), &before);
    let source = failure.cause();
    let journal_error = match source {
        RuntimeError::StorageJournalAppend { source } => source.as_ref(),
        RuntimeError::AdmissionHeaderPersistenceFailed { source } => source.as_ref(),
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected storage journal error, got {other:?}"
            )));
        }
    };
    match journal_error {
        vb_storage::JournalError::DuplicateEvent { run: r, seq } => {
            proptest::prop_assert_eq!(
                r.get(),
                run.get(),
                "DuplicateEvent must carry the colliding run"
            );
            proptest::prop_assert_eq!(
                seq.get(),
                first_queued_seq,
                "DuplicateEvent must carry the colliding seq"
            );
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected DuplicateEvent, got {other:?}"
            )));
        }
    }
    let after = runtime.pending_boundary_snapshot(64);
    proptest::prop_assert_eq!(after.active_run_count(), 1);
    proptest::prop_assert_eq!(
        after.pending_timer_count(),
        1,
        "a failed durable shutdown must not erase its pending timer authority"
    );
    proptest::prop_assert_eq!(
        after
            .shards()
            .first()
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing shard"))?
            .pending_timers(),
        before
            .shards()
            .first()
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing shard"))?
            .pending_timers()
    );
    proptest::prop_assert!(queue.pending_profile_counts()?.journaled > 0);
    Ok(())
}

#[test]
fn successful_shutdown_reports_suspended_authority_without_cancelling_run()
-> proptest::test_runner::TestCaseResult {
    let (_dir, journal, queue) =
        storage().map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let mut runtime = runtime(&journal, &queue)?;
    let run = RunId::new(701);
    let workflow = waiting_workflow()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    accept_workflow(&journal, &workflow, &[])
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    runtime.submit_direct(run, workflow)?;
    proptest::prop_assert!(runtime.tick_all()?);
    let before = runtime.pending_boundary_snapshot(64);
    let queued = queue.pending_profile_counts()?.journaled;
    let report = runtime.shutdown_graceful()?;
    proptest::prop_assert_eq!(report.commands_drained(), 0);
    proptest::prop_assert_eq!(report.remaining(), &before);
    proptest::prop_assert_eq!(report.timers_released(), 1);
    proptest::prop_assert_eq!(report.journal().drained, queued);
    proptest::prop_assert_eq!(queue.pending_profile_counts()?.journaled, 0);
    proptest::prop_assert_eq!(runtime.pending_boundary_snapshot(64).active_run_count(), 1);
    proptest::prop_assert_eq!(
        runtime.pending_boundary_snapshot(64).pending_timer_count(),
        0
    );
    let events = journal.events_for_run(run)?;
    let scheduled = events
        .iter()
        .filter(|event| matches!(event, JournalEvent::WaitScheduledEvent { .. }))
        .count();
    proptest::prop_assert_eq!(scheduled, 1);
    proptest::prop_assert!(
        !events.iter().any(|event| matches!(
            event,
            JournalEvent::RunCancelled { .. } | JournalEvent::RunFinished { .. }
        )),
        "assertion failed: {}",
        stringify!(!events.iter().any(|event| matches!(
            event,
            JournalEvent::RunCancelled { .. } | JournalEvent::RunFinished { .. }
        )))
    );
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(false));
    let repeated = runtime.shutdown_graceful()?;
    proptest::prop_assert_eq!(repeated.commands_drained(), 0);
    proptest::prop_assert_eq!(repeated.journal().drained, 0);
    proptest::prop_assert_eq!(repeated.timers_released(), 0);
    proptest::prop_assert_eq!(repeated.remaining().active_run_count(), 1);
    proptest::prop_assert_eq!(journal.events_for_run(run)?, events);
    Ok(())
}

#[test]
fn full_command_queue_drains_exact_count_and_completes_real_runs()
-> proptest::test_runner::TestCaseResult {
    let (_dir, journal, queue) =
        storage().map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let config = crate::shard::ShardConfig {
        command_queue_capacity: 2,
        policy: vb_core::policy::RuntimePolicy::Journaled,
        ..Default::default()
    };
    let mut runtime = super::Runtime::new(
        std::num::NonZeroUsize::MIN,
        config,
        std::sync::Arc::new(crate::journal::QueuedStorageRuntimeJournal::journaled(
            journal.clone(),
            queue.clone(),
        )),
    )?;
    for run in [RunId::new(710), RunId::new(711)] {
        let workflow = finished_workflow()
            .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
        accept_workflow(&journal, &workflow, &[])
            .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
        runtime.submit_direct(run, workflow)?;
    }
    let workflow = finished_workflow()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    accept_workflow(&journal, &workflow, &[])
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    proptest::prop_assert_eq!(
        runtime.submit_direct(RunId::new(712), workflow),
        Err(RuntimeError::QueueFull)
    );
    proptest::prop_assert_eq!(
        runtime.pending_boundary_snapshot(64).command_queue_depth(),
        2
    );
    let report = runtime.shutdown_graceful()?;
    proptest::prop_assert_eq!(report.commands_drained(), 2);
    proptest::prop_assert_eq!(report.remaining().command_queue_depth(), 0);
    proptest::prop_assert_eq!(report.remaining().active_run_count(), 0);
    for run in [RunId::new(710), RunId::new(711)] {
        proptest::prop_assert!(
            journal
                .events_for_run(run)?
                .iter()
                .any(|event| matches!(event, JournalEvent::RunFinished { .. })),
            "assertion failed: {}",
            stringify!(
                journal
                    .events_for_run(run)?
                    .iter()
                    .any(|event| matches!(event, JournalEvent::RunFinished { .. }))
            )
        );
    }
    proptest::prop_assert_eq!(queue.pending_profile_counts()?.journaled, 0);
    Ok(())
}

#[test]
fn explicit_shutdown_sentinel_reports_commands_it_did_not_process()
-> proptest::test_runner::TestCaseResult {
    let (_dir, journal, queue) =
        storage().map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let mut runtime = runtime(&journal, &queue)?;
    let shard = runtime
        .shards
        .first()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing shard"))?;
    shard.enqueue(crate::shard::ShardCommand::Shutdown)?;
    runtime.inspect_run(RunId::new(720), 9)?;
    let report = runtime.shutdown_graceful()?;
    proptest::prop_assert_eq!(report.commands_drained(), 1);
    proptest::prop_assert_eq!(report.remaining().command_queue_depth(), 1);
    proptest::prop_assert_eq!(
        runtime.pending_boundary_snapshot(64).command_queue_depth(),
        1
    );
    proptest::prop_assert_eq!(
        runtime
            .shutdown_graceful()?
            .remaining()
            .command_queue_depth(),
        1
    );
    Ok(())
}

#[test]
fn suspended_action_report_keeps_actual_ticket_and_frame() -> proptest::test_runner::TestCaseResult
{
    let (_dir, journal, queue) =
        storage().map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let mut runtime = runtime(&journal, &queue)?;
    let run = RunId::new(730);
    submit_action(&runtime, &journal, run)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    proptest::prop_assert!(runtime.tick_all()?);
    let before = runtime.pending_boundary_snapshot(64);
    proptest::prop_assert_eq!(before.pending_action_count(), 1);
    let report = runtime.shutdown_graceful()?;
    proptest::prop_assert_eq!(report.remaining(), &before);
    let shard = report
        .remaining()
        .shards()
        .first()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing shard"))?;
    proptest::prop_assert_eq!(shard.active_runs(), &[run]);
    let pending = shard
        .pending_actions()
        .first()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing action"))?;
    proptest::prop_assert_eq!(pending.run_id(), run);
    proptest::prop_assert_eq!(pending.ticket().run, run);
    proptest::prop_assert_eq!(
        runtime.pending_boundary_snapshot(64).pending_action_count(),
        1
    );
    proptest::prop_assert!(
        !journal.events_for_run(run)?.iter().any(|event| matches!(
            event,
            JournalEvent::RunCancelled { .. } | JournalEvent::ActionAbandoned { .. }
        )),
        "assertion failed: {}",
        stringify!(!journal.events_for_run(run)?.iter().any(|event| matches!(
            event,
            JournalEvent::RunCancelled { .. } | JournalEvent::ActionAbandoned { .. }
        )))
    );
    Ok(())
}

#[test]
fn report_bounds_details_without_losing_actual_totals() -> proptest::test_runner::TestCaseResult {
    let dir = tempfile::tempdir()?;
    let journal = std::sync::Arc::new(vb_storage::FjallJournal::open(dir.path(), None)?);
    let queue = std::sync::Arc::new(vb_storage::JournalWriterQueue::new(
        2048,
        64,
        vb_storage::StorageLimits::DEFAULT,
    )?);
    let mut runtime = runtime(&journal, &queue)?;
    for id in 1..=65 {
        let workflow = waiting_workflow()
            .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
        accept_workflow(&journal, &workflow, &[])
            .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
        runtime.submit_direct(RunId::new(id), workflow)?;
        proptest::prop_assert!(runtime.tick_all()?);
    }
    let report = runtime.shutdown_graceful()?;
    proptest::prop_assert_eq!(report.remaining().active_run_count(), 65);
    proptest::prop_assert_eq!(report.remaining().pending_timer_count(), 65);
    proptest::prop_assert_eq!(report.timers_released(), 65);
    proptest::prop_assert!(report.remaining().truncated());
    let shard = report
        .remaining()
        .shards()
        .first()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing shard"))?;
    proptest::prop_assert_eq!(shard.active_runs().len(), 64);
    proptest::prop_assert_eq!(shard.pending_timers().len(), 64);
    proptest::prop_assert_eq!(
        runtime.pending_boundary_snapshot(128).active_run_count(),
        65
    );
    Ok(())
}

#[path = "shutdown_failure_tests.rs"]
mod failure_tests;

#[path = "shutdown_model_tests.rs"]
mod shutdown_model;

#[test]
fn a_shutdown_with_a_backlog_larger_than_the_journal_queue_runs_every_command()
-> Result<(), Box<dyn std::error::Error>> {
    let (_dir, journal, queue) = storage()?;
    let mut runtime = runtime(&journal, &queue)?;
    let workflow = waiting_workflow()?;
    accept_workflow(&journal, &workflow, &[])?;
    let runs = (1000..1150_u64).map(RunId::new).collect::<Vec<_>>();
    for run in &runs {
        runtime.submit_direct(*run, workflow.clone())?;
        runtime.tick_all()?;
        queue.drain_all(&journal)?;
    }
    for run in &runs {
        runtime.cancel_run_from_ipc(*run)?;
    }
    let report = runtime.shutdown_graceful()?;
    check_assert_eq!(report.commands_drained(), runs.len());
    check_assert_eq!(report.remaining().command_queue_depth(), 0);
    check_assert_eq!(report.remaining().active_run_count(), 0);
    check_assert_eq!(report.journal().drained, runs.len());
    for run in runs {
        let last = journal.events_for_run(run)?.pop();
        check_condition!(
            matches!(last, Some(JournalEvent::RunCancelled { .. })),
            "accepted cancel of {run:?} was lost: {last:?}"
        );
    }
    Ok(())
}

#[test]
fn a_failure_batch_leaves_out_a_checkpoint_that_would_not_fit_it()
-> Result<(), Box<dyn std::error::Error>> {
    use crate::shard::run_failure::{BudgetGate, FailurePrefix};
    let (_dir, journal, queue) = storage()?;
    let mut runtime = runtime(&journal, &queue)?;
    let workflow = waiting_workflow()?;
    accept_workflow(&journal, &workflow, &[])?;
    let run = RunId::new(780);
    runtime.submit_direct(run, workflow)?;
    runtime.tick_all()?;
    let shard = &runtime.shards[0];
    let state = shard.run_state_get(run).ok_or("state")?;
    let limit = u64::from(vb_storage::MAX_JOURNAL_EVENT_PAYLOAD_BYTES);
    // A gate decision may take up to `limit - 4_096` bytes of the same batch.
    for (bytes, rows) in [(0, 2), (limit - 4_096, 2), (limit - 1_100, 1), (limit, 1)] {
        let plan = shard
            .plan_run_failure(
                run,
                FailurePrefix { events: 1, bytes },
                state.frame.pc(),
                state,
                BudgetGate::Waived,
            )?
            .ok_or("waived")?;
        check_assert_eq!(plan.tail.len(), rows, "{bytes}");
    }
    Ok(())
}

#[path = "inspect_mailbox.rs"]
mod inspect_mailbox;
