use crate::journal::StorageRuntimeJournal;
use proptest::{prop_assert, prop_assert_eq, prop_assert_ne};
use vb_storage::{FjallJournal, JournalEvent};

type ResultOf<T = ()> = Result<T, TestCaseError>;
const RUN: RunId = RunId::new(90_001);

fn workflow() -> ResultOf<vb_core::CompiledWorkflow> {
    let mut parts = action_then_finish_workflow()
        .ok_or_else(|| TestCaseError::fail("fixture"))?
        .to_parts();
    let do_step = parts
        .nodes
        .first_mut()
        .ok_or_else(|| TestCaseError::fail("missing action"))?;
    do_step.kind = CompiledNodeKind::Do {
        action: ActionId::new(0),
        input: SlotIdx::ZERO,
    };
    do_step.retry = Some(vb_core::workflow::CompiledRetryPolicy {
        max_attempts: 3,
        delay_ms: 100,
    });
    parts.digest = WorkflowDigest::from_bytes([0; 32]);
    parts.digest = WorkflowDigest::from_bytes(blake3::hash(&postcard::to_allocvec(&parts)?).into());
    Ok(vb_core::CompiledWorkflow::try_from_parts(parts)?)
}

fn open(path: &std::path::Path) -> ResultOf<(Arc<FjallJournal>, Runtime)> {
    let journal = Arc::new(FjallJournal::open(path, None)?);
    let runtime = Runtime::new(
        NonZeroUsize::MIN,
        ShardConfig {
            policy: RuntimePolicy::Journaled,
            ..runtime_config()
        },
        StorageRuntimeJournal::shared_strict(Arc::clone(&journal)),
    )?;
    Ok((journal, runtime))
}

fn retry_contract() -> ActionContract {
    ActionContract {
        required_capabilities: Box::default(),
        ..action_contract(ActionId::new(0), 1, 1)
    }
}

fn start(journal: &FjallJournal, runtime: &mut Runtime) -> ResultOf<ActionTicket> {
    let wf = workflow()?;
    let contract = retry_contract();
    vb_storage::submit_artifact_with_contracts(
        journal,
        &wf,
        RuntimePolicy::Journaled,
        core::slice::from_ref(&contract),
    )?;
    schedule_retry(runtime, wf, contract)
}

fn schedule_retry(
    runtime: &mut Runtime,
    wf: vb_core::CompiledWorkflow,
    contract: ActionContract,
) -> ResultOf<ActionTicket> {
    runtime.submit_direct_with_inputs_grants_and_contracts(
        RUN,
        wf,
        Box::from([(SlotIdx::ZERO, SlotValue::I64(42))]),
        CapabilitySet::empty(),
        Box::from([contract]),
    )?;
    prop_assert!(runtime.tick_all()?);
    let ticket = runtime
        .lookup_pending_action_ticket(RUN, 0)
        .ok_or_else(|| TestCaseError::fail("initial action"))?;
    runtime.fail_action(ticket, ActionFailureCode::Timeout.into())?;
    prop_assert!(runtime.tick_all()?);
    Ok(ticket)
}

fn at(origin: Instant, ms: u64) -> ResultOf<Instant> {
    origin
        .checked_add(Duration::from_millis(ms))
        .ok_or_else(|| TestCaseError::fail("virtual time overflow"))
}

fn wire_generation(events: &[RuntimeJournalEvent], failed: ActionTicket) -> ResultOf<u64> {
    // Volatile events carry no explicit sequence. Count from the first event of
    // this submission, independent of the generation assigned to its live timer.
    let Some((RuntimeJournalEvent::RetryTimerScheduled { run, step, timer }, prefix)) =
        events.split_last()
    else {
        return Err(TestCaseError::fail("missing scheduled retry"));
    };
    prop_assert_eq!((*run, *step), (RUN, failed.step));
    prop_assert_eq!(timer.failed_ticket, failed);
    prop_assert_eq!(
        (timer.scheduled_unix_ms, timer.deadline_unix_ms),
        (1_000, 1_100)
    );
    prop_assert_eq!(
        prefix.last(),
        Some(&RuntimeJournalEvent::ActionFailed {
            run: RUN,
            step: failed.step,
            action: failed.action,
            attempt: failed.attempt,
        })
    );
    timer.validate()?;
    let checkpoint = crate::run_checkpoint::decode_checkpoint_payload(&timer.checkpoint)?;
    let sequence = u64::try_from(prefix.len())?;
    prop_assert_eq!(checkpoint.prior_seq.checked_add(1), Some(sequence));
    prop_assert_eq!(
        timer.generation,
        sequence,
        "retry event must retain journal sequence"
    );
    Ok(timer.generation)
}

#[test]
fn retry_dst_resubmission_retains_wire_identity() -> ResultOf {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(NonZeroUsize::MIN, runtime_config(), journal.clone())?;
    let origin = Instant::now();
    let due = at(origin, 101)?;
    let (retired, live, prefix) = with_test_time(origin, Some(1_000), || -> ResultOf<_> {
        let initial = schedule_retry(&mut runtime, workflow()?, retry_contract())?;
        let retired = runtime.capture_timer_entry(RUN)?;
        let first_wire = wire_generation(&journal.snapshot()?, initial)?;
        runtime.cancel_run(RUN)?;
        prop_assert!(runtime.tick_all()?);
        let start = journal.snapshot()?.len();
        let repeated = schedule_retry(&mut runtime, workflow()?, retry_contract())?;
        let live = runtime.capture_timer_entry(RUN)?;
        let prefix = journal.snapshot()?;
        let second_wire = wire_generation(
            prefix
                .get(start..)
                .ok_or_else(|| TestCaseError::fail("lost prefix"))?,
            repeated,
        )?;
        prop_assert_eq!(second_wire, first_wire);
        for entry in [retired, live] {
            prop_assert_eq!(
                (entry.run, entry.kind, entry.deadline),
                (RUN, PendingTimerKind::Wait, due)
            );
        }
        prop_assert_ne!(
            retired.generation,
            live.generation,
            "reused live retry generation"
        );
        Ok((retired, live, prefix))
    })?;
    with_test_time(due, Some(1_101), || -> ResultOf {
        prop_assert_eq!(
            runtime.timer_entry_fired(retired),
            Err(RuntimeError::InvalidTimerFire)
        );
        prop_assert_eq!(runtime.capture_timer_entry(RUN)?, live);
        prop_assert_eq!(&journal.snapshot()?, &prefix);
        runtime.timer_entry_fired(live)?;
        prop_assert!(runtime.tick_all()?);
        let retry = runtime
            .lookup_pending_action_ticket(RUN, 0)
            .ok_or_else(|| TestCaseError::fail("retry missing"))?;
        prop_assert_eq!(retry.attempt, 2);
        prop_assert_eq!(
            runtime.timer_entry_fired(live),
            Err(RuntimeError::InvalidTimerFire)
        );
        let resolved = journal.snapshot()?;
        prop_assert_eq!(
            resolved
                .iter()
                .filter(|event| matches!(event, RuntimeJournalEvent::WaitResolved { .. }))
                .count(),
            1
        );
        prop_assert!(runtime.tick_all()?);
        prop_assert_eq!(journal.snapshot()?, resolved);
        Ok(())
    })
}

fn assert_retry_resume_blocked(
    runtime: &mut Runtime,
    journal: &FjallJournal,
    entry: crate::shard::timer_wheel::TimerEntry,
    prefix: &[JournalEvent],
) -> ResultOf {
    prop_assert_eq!(
        runtime.tick_all(),
        Err(RuntimeError::NotResumable {
            run: RUN,
            current_state: crate::shard::RuntimeState::Resumable,
        })
    );
    prop_assert_eq!(runtime.lookup_pending_action_ticket(RUN, 0), None);
    prop_assert_eq!(runtime.capture_timer_entry(RUN)?, entry);
    prop_assert_eq!(journal.events_for_run_full(RUN)?, prefix);
    Ok(())
}

#[test]
fn retry_recovery_obeys_both_clocks() -> ResultOf {
    // At elapsed 20ms, restart with a normal, rewound, exactly due, or overdue
    // wall clock. Expected offsets include the one-millisecond retry guard.
    for (restart_wall, due_ms) in [
        (None, 101),
        (Some(1_020), 101),
        (Some(1_005), 116),
        (Some(1_100), 21),
        (Some(9_000), 21),
    ] {
        let directory = tempfile::tempdir()?;
        let (mut journal, mut runtime) = open(directory.path())?;
        let origin = Instant::now();
        let initial = with_test_time(origin, Some(1_000), || start(&journal, &mut runtime))?;
        let prefix = journal.events_for_run_full(RUN)?;
        let Some(JournalEvent::RetryTimerScheduled { timer, .. }) = prefix.last() else {
            return Err(TestCaseError::fail("expected durable retry"));
        };
        prop_assert_eq!(
            (timer.scheduled_unix_ms, timer.deadline_unix_ms),
            (1_000, 1_100)
        );
        prop_assert_eq!(
            runtime.capture_timer_entry(RUN)?.deadline,
            at(origin, 101)?,
            "live retry due instant differs"
        );
        if let Some(wall) = restart_wall {
            drop(runtime);
            drop(journal);
            (journal, runtime) = open(directory.path())?;
            for (invalid, reason) in [
                (Some(980), "budget_origin_future"),
                (None, "wall_clock_unavailable"),
            ] {
                let refusal =
                    with_test_time(at(origin, 20)?, invalid, || runtime.recover_and_resume(RUN));
                prop_assert_eq!(
                    refusal,
                    Err(RuntimeError::RecoveryCannotResume {
                        reason: reason.into()
                    })
                );
                prop_assert_eq!(
                    runtime.pending_boundary_snapshot(1).command_queue_depth(),
                    0
                );
                prop_assert!(runtime.list_active_runs(1, None).is_empty());
                prop_assert_eq!(&journal.events_for_run_full(RUN)?, &prefix);
            }
            with_test_time(at(origin, 20)?, Some(wall), || -> ResultOf {
                runtime.recover_and_resume(RUN)?;
                prop_assert!(runtime.tick_all()?);
                Ok(())
            })?;
        }
        let entry = runtime.capture_timer_entry(RUN)?;
        prop_assert_eq!(entry.generation, timer.generation);
        prop_assert_eq!(
            entry.deadline,
            at(origin, due_ms)?,
            "recovered retry due instant differs"
        );
        // Once armed, neither a forward nor a backward wall jump affects delivery.
        with_test_time(
            at(
                origin,
                due_ms
                    .checked_sub(1)
                    .ok_or_else(|| TestCaseError::fail("zero deadline"))?,
            )?,
            Some(50_000),
            || -> ResultOf {
                runtime.resume_run(RUN)?;
                assert_retry_resume_blocked(&mut runtime, &journal, entry, &prefix)?;
                prop_assert!(runtime.tick_all()?);
                prop_assert_eq!(runtime.lookup_pending_action_ticket(RUN, 0), None);
                prop_assert_eq!(runtime.capture_timer_entry(RUN)?, entry);
                prop_assert_eq!(&journal.events_for_run_full(RUN)?, &prefix);
                Ok(())
            },
        )?;
        with_test_time(entry.deadline, Some(500), || -> ResultOf {
            runtime.resume_run(RUN)?;
            assert_retry_resume_blocked(&mut runtime, &journal, entry, &prefix)?;
            prop_assert!(runtime.tick_all()?);
            let retry = runtime
                .lookup_pending_action_ticket(RUN, 0)
                .ok_or_else(|| TestCaseError::fail("retry missing"))?;
            prop_assert_eq!(retry.attempt, 2);
            prop_assert_eq!(retry.idempotency_key, initial.idempotency_key);
            prop_assert_eq!(
                runtime.timer_entry_fired(entry),
                Err(RuntimeError::InvalidTimerFire)
            );
            let resolved = journal.events_for_run_full(RUN)?;
            prop_assert_eq!(
                resolved
                    .iter()
                    .filter(|e| matches!(e, JournalEvent::WaitResolvedEvent { .. }))
                    .count(),
                1
            );
            prop_assert!(
                matches!(
                    resolved.get(prefix.len()..),
                    Some([
                        JournalEvent::StepStarted { run: started_run, step: started_step, .. },
                        JournalEvent::WaitResolvedEvent { run, step, .. },
                        JournalEvent::ActionScheduledTicket { ticket, .. },
                    ]) if *started_run == RUN && *started_step == initial.step
                        && *run == RUN && *step == initial.step && *ticket == retry
                ),
                "only the timer may issue the new attempt, and it does so once"
            );
            prop_assert!(runtime.tick_all()?);
            prop_assert_eq!(journal.events_for_run_full(RUN)?, resolved);
            Ok(())
        })?;
    }
    Ok(())
}
