fn reopen_at_suspension(path: &Path) -> TraceResult<(Arc<FjallJournal>, Runtime)> {
    let db = Arc::new(FjallJournal::open(path, None)?);
    let prefix = db.events_for_run_full(TRACE_RUN)?;
    let mut runtime = strict_runtime(StorageRuntimeJournal::shared_strict(db.clone()))?;
    runtime.recover_and_resume(TRACE_RUN)?;
    runtime.tick_all()?;
    prop_assert_eq!(db.events_for_run_full(TRACE_RUN)?, prefix);
    Ok((db, runtime))
}

fn at_retry_ask(
    path: &Path,
    cold: bool,
) -> TraceResult<(Arc<FjallJournal>, Runtime, crate::shard::AskTicket)> {
    let shape = Shape::RetryAsk;
    let mut db = Arc::new(FjallJournal::open(path, None)?);
    let mut runtime = strict_runtime(StorageRuntimeJournal::shared_strict(db.clone()))?;
    submit(&db, &mut runtime, shape)?;
    for _ in 0..MAX_ROUNDS {
        runtime.tick_all()?;
        let delivery =
            next_delivery(&runtime, shape).ok_or_else(|| TestCaseError::fail("no pending work"))?;
        if cold && matches!(delivery, Delivery::Complete(_)) {
            drop(runtime);
            drop(db);
            (db, runtime) = reopen_at_suspension(path)?;
        }
        if let Delivery::Answer(original) = delivery {
            if cold {
                drop(runtime);
                drop(db);
                (db, runtime) = reopen_at_suspension(path)?;
            }
            return Ok((db, runtime, original));
        }
        deliver(&mut runtime, delivery, shape).map_err(TestCaseError::fail)?;
    }
    Err(TestCaseError::fail("ask never reached"))
}

fn budget_suffix(
    cold: bool,
    transitions: u64,
    executable: u32,
    finished: bool,
) -> TraceResult<Vec<JournalEvent>> {
    let dir = tempfile::tempdir()?;
    let (db, mut runtime, ticket) = at_retry_ask(dir.path(), cold)?;
    let prefix = db.events_for_run_full(TRACE_RUN)?;
    let state = runtime
        .shard_for_mut(TRACE_RUN)?
        .run_state_get_mut(TRACE_RUN)
        .ok_or_else(|| TestCaseError::fail("missing installed frame"))?;
    prop_assert_eq!(state.frame.executed(), 4);
    let admission = state
        .admission
        .take()
        .ok_or_else(|| TestCaseError::fail("missing admission"))?;
    let mut budget = admission
        .budget()
        .ok_or_else(|| TestCaseError::fail("missing budget"))?;
    budget.max_transitions = transitions;
    budget.max_steps_executable = executable;
    state.admission = Some(admission.with_attached_budget(budget));
    deliver(&mut runtime, Delivery::Answer(ticket), Shape::RetryAsk)
        .map_err(TestCaseError::fail)?;
    for _ in 0..3 {
        runtime.tick_all()?;
    }
    let rows = db.events_for_run_full(TRACE_RUN)?;
    prop_assert!(rows.starts_with(&prefix));
    let suffix = rows
        .get(prefix.len()..)
        .ok_or_else(|| TestCaseError::fail("missing suffix"))?;
    prop_assert_eq!(
        suffix
            .iter()
            .filter(|e| matches!(e, JournalEvent::RunFinished { .. }))
            .count(),
        usize::from(finished)
    );
    prop_assert_eq!(
        suffix
            .iter()
            .filter(|e| matches!(e, JournalEvent::RunFailedEvent { .. }))
            .count(),
        usize::from(!finished)
    );
    let started: Vec<_> = suffix
        .iter()
        .filter_map(|e| match e {
            JournalEvent::StepStarted { step, .. } => Some(step.get()),
            _ => None,
        })
        .collect();
    let expected: &[u16] = match transitions {
        4 => &[],
        5 => &[4],
        _ => &[4, 5],
    };
    prop_assert_eq!(started.as_slice(), expected);
    Ok(suffix.to_vec())
}

fn historical_checkpoint_case(operator: bool) -> TestCaseResult {
    let shape = Shape::Retry;
    let directory = tempfile::tempdir()?;
    let db = Arc::new(FjallJournal::open(directory.path(), None)?);
    let mut live = strict_runtime(StorageRuntimeJournal::shared_strict(db.clone()))?;
    submit(&db, &mut live, shape)?;
    live.tick_all()?;
    let ticket = live
        .lookup_pending_action_ticket(TRACE_RUN, 1)
        .ok_or_else(|| TestCaseError::fail("missing first dispatch"))?;
    live.fail_action(
        ticket,
        if operator {
            ActionFailureCode::Rejected
        } else {
            ActionFailureCode::Timeout
        }
        .into(),
    )?;
    live.tick_all()?;
    let mut rows = db.events_for_run_full(TRACE_RUN)?;
    let inputs = db
        .run_inputs(TRACE_RUN)?
        .ok_or_else(|| TestCaseError::fail("missing inputs"))?;
    let head = rows
        .last_mut()
        .ok_or_else(|| TestCaseError::fail("missing retry head"))?;
    let next_seq = vb_storage::EventSeq::new(
        head.seq()
            .get()
            .checked_add(1)
            .ok_or_else(|| TestCaseError::fail("sequence overflow"))?,
    );
    let (payload, digest) = match head {
        JournalEvent::RetryCheckpoint {
            payload,
            payload_digest,
            ..
        } if operator => (payload, payload_digest),
        JournalEvent::RetryTimerScheduled { timer, .. } if !operator => {
            (&mut timer.checkpoint, &mut timer.checkpoint_digest)
        }
        other => {
            return Err(TestCaseError::fail(format!(
                "unexpected retry head: {other:?}"
            )));
        }
    };
    let mut checkpoint: crate::run_checkpoint::RunCheckpointV1 = postcard::from_bytes(payload)?;
    prop_assert_eq!(checkpoint.frame.executed, 1);
    checkpoint.frame.executed = 0;
    *payload = postcard::to_allocvec(&checkpoint)?;
    *digest = *blake3::hash(payload).as_bytes();
    let admission = rows
        .get(..4)
        .ok_or_else(|| TestCaseError::fail("missing admission"))?;
    let altered = tempfile::tempdir()?;
    drop(seed(
        altered.path(),
        &shape.workflow()?,
        &shape.contracts(),
        &inputs,
        admission,
        &rows,
    )?);
    let cold_db = Arc::new(FjallJournal::open(altered.path(), None)?);
    let mut cold = strict_runtime(StorageRuntimeJournal::shared_strict(cold_db.clone()))?;
    let refused = if operator {
        cold.recover_retry(TRACE_RUN, checkpoint, next_seq)
    } else {
        cold.recover_and_resume(TRACE_RUN)
    };
    prop_assert_eq!(
        refused,
        Err(crate::RuntimeError::RecoveryCannotResume {
            reason: String::from("execution_accounting_unproven")
        })
    );
    let before = cold.pending_boundary_snapshot(8);
    prop_assert_eq!(
        (before.command_queue_depth(), before.active_run_count()),
        (0, 0)
    );
    cold.tick_all()?;
    let after = cold.pending_boundary_snapshot(8);
    prop_assert_eq!(
        (
            after.active_run_count(),
            after.pending_action_count(),
            after.pending_timer_count()
        ),
        (0, 0, 0)
    );
    prop_assert_eq!(cold_db.events_for_run_full(TRACE_RUN)?, rows);
    Ok(())
}

#[test]
fn commit_boundary_census_rejects_undercharged_retry_checkpoints() -> TestCaseResult {
    with_test_time(Instant::now(), Some(1_000), || {
        historical_checkpoint_case(false)?;
        historical_checkpoint_case(true)
    })
}

#[test]
fn commit_boundary_census_hard_limits_survive_two_cold_opens() -> TestCaseResult {
    with_test_time(Instant::now(), Some(1_000), || {
        for (transitions, executable, finished) in [
            (4, 20, false),
            (5, 20, false),
            (6, 20, true),
            (20, 5, false),
            (20, 6, true),
        ] {
            let live = budget_suffix(false, transitions, executable, finished)?;
            prop_assert_eq!(
                budget_suffix(true, transitions, executable, finished)?,
                live
            );
        }
        Ok(())
    })
}
