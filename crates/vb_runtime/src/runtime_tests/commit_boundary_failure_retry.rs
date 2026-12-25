const WALL_CLOCK: Option<u64> = Some(1_000);

fn open(path: &Path) -> TraceResult<(Arc<FjallJournal>, Runtime)> {
    let db = Arc::new(FjallJournal::open(path, None)?);
    let runtime = strict_runtime(StorageRuntimeJournal::shared_strict(db.clone()))?;
    Ok((db, runtime))
}

/// Hands the run's last durable event to an operator retry.
fn retry_from_journal(db: &FjallJournal, runtime: &mut Runtime) -> TestCaseResult {
    let rows = db.events_for_run_full(TRACE_RUN)?;
    let Some(JournalEvent::RetryCheckpoint { payload, seq, .. }) = rows.last() else {
        return Err(TestCaseError::fail(format!(
            "a failed run must end with its checkpoint, got {:?}",
            rows.last()
        )));
    };
    let checkpoint = crate::run_checkpoint::decode_checkpoint_payload(payload)?;
    runtime.recover_retry(
        TRACE_RUN,
        checkpoint,
        vb_storage::EventSeq::new(seq.get() + 1),
    )?;
    runtime.tick_all()?;
    Ok(())
}

fn scheduled_fences(rows: &[JournalEvent]) -> Vec<u64> {
    rows.iter()
        .filter_map(|row| match row {
            JournalEvent::ActionScheduledTicket { ticket, .. } => Some(ticket.fencing_token),
            _ => None,
        })
        .collect()
}

#[test]
fn timed_out_ask_is_asked_again_by_every_retry_after_restart() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, WALL_CLOCK, || -> TestCaseResult {
        let shape = Shape::AskDeadline;
        let dir = tempfile::tempdir()?;
        let (db, mut live) = open(dir.path())?;
        submit(&db, &mut live, shape)?;
        live.tick_all()?;
        time_out(&mut live)?;
        drop(live);
        drop(db);

        let (db, mut second) = open(dir.path())?;
        retry_from_journal(&db, &mut second)?;
        time_out(&mut second)?;
        drop(second);
        drop(db);

        let (db, mut third) = open(dir.path())?;
        retry_from_journal(&db, &mut third)?;
        let ticket = third
            .lookup_pending_ask_ticket(TRACE_RUN, shape.ask_step())
            .ok_or_else(|| TestCaseError::fail("the retry must ask again"))?;
        deliver(&mut third, Delivery::Answer(ticket), shape).map_err(TestCaseError::fail)?;
        third.tick_all()?;
        prop_assert_eq!(
            third.counters_snapshot().runs_completed,
            1,
            "history {}",
            labels_of(&db.events_for_run_full(TRACE_RUN)?)
        );
        Ok(())
    })
}

fn time_out(runtime: &mut Runtime) -> TestCaseResult {
    let entry = runtime.capture_timer_entry(TRACE_RUN)?;
    deliver(runtime, Delivery::Advance(entry), Shape::AskDeadline).map_err(TestCaseError::fail)?;
    runtime.tick_all()?;
    prop_assert_eq!(runtime.counters_snapshot().runs_failed, 1);
    prop_assert_eq!(runtime.retry_withheld(TRACE_RUN), None);
    Ok(())
}

#[test]
fn operator_retry_after_restart_issues_a_larger_fence() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, WALL_CLOCK, || -> TestCaseResult {
        let shape = Shape::Action;
        let dir = tempfile::tempdir()?;
        let (db, mut live) = open(dir.path())?;
        submit(&db, &mut live, shape)?;
        live.tick_all()?;
        let ticket = live
            .lookup_pending_action_ticket(TRACE_RUN, 1)
            .ok_or_else(|| TestCaseError::fail("missing first dispatch"))?;
        live.fail_action(ticket, ActionFailureCode::Rejected.into())?;
        live.tick_all()?;
        drop(live);
        drop(db);

        let (db, mut cold) = open(dir.path())?;
        retry_from_journal(&db, &mut cold)?;
        prop_assert_eq!(
            scheduled_fences(&db.events_for_run_full(TRACE_RUN)?),
            vec![1, 2]
        );
        Ok(())
    })
}

/// Two actions, a wait, and an action that only runs once the wait is over.
fn actions_around_a_wait() -> TraceResult<CompiledWorkflow> {
    let step = |index, kind, output: Option<u16>, next: Option<u16>| {
        node(
            StepIdx::new(index),
            kind,
            output.map(SlotIdx::new),
            next.map(StepIdx::new),
        )
    };
    let action = CompiledNodeKind::Do {
        action: ActionId::new(0),
        input: SlotIdx::ZERO,
    };
    let mut parts = Shape::Action.workflow()?.to_parts();
    parts.name = "actions_around_a_wait".into();
    parts.digest = WorkflowDigest::from_bytes([0; 32]);
    parts.constants = Box::from([ConstValue::I64(100)]);
    parts.nodes = Box::from([
        step(
            0,
            CompiledNodeKind::SetConst {
                value: ConstIdx::new(0),
            },
            Some(0),
            Some(1),
        ),
        step(1, action.clone(), Some(1), Some(2)),
        step(2, action.clone(), Some(1), Some(3)),
        step(
            3,
            CompiledNodeKind::WaitUntil {
                deadline_slot: SlotIdx::ZERO,
            },
            None,
            Some(4),
        ),
        step(4, action, Some(1), Some(5)),
        step(
            5,
            CompiledNodeKind::Finish {
                result: SlotIdx::new(1),
            },
            None,
            None,
        ),
    ]);
    parts.digest = WorkflowDigest::from_bytes(blake3::hash(&postcard::to_allocvec(&parts)?).into());
    Ok(CompiledWorkflow::try_from_parts(parts)?)
}

#[test]
fn fences_grow_across_two_recoveries_of_a_waiting_run() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, WALL_CLOCK, || -> TestCaseResult {
        let dir = tempfile::tempdir()?;
        let (db, mut runtime) = open(dir.path())?;
        let workflow = actions_around_a_wait()?;
        let contracts = Shape::Action.contracts();
        vb_storage::submit_artifact_with_contracts(
            &db,
            &workflow,
            RuntimePolicy::Strict,
            &contracts,
        )?;
        runtime.submit_direct_with_grants_and_contracts(
            TRACE_RUN,
            workflow,
            CapabilitySet::empty(),
            contracts.into_boxed_slice(),
        )?;
        runtime.tick_all()?;
        complete_pending_action(&mut runtime, 1)?;
        complete_pending_action(&mut runtime, 2)?;
        drop(runtime);
        drop(db);

        let (first_db, mut first) = open(dir.path())?;
        first.recover_and_resume(TRACE_RUN)?;
        first.tick_all()?;
        prop_assert!(
            first.capture_timer_entry(TRACE_RUN).is_ok(),
            "still waiting"
        );
        drop(first);
        drop(first_db);

        let (db, mut second) = open(dir.path())?;
        second.recover_and_resume(TRACE_RUN)?;
        second.tick_all()?;
        let entry = second.capture_timer_entry(TRACE_RUN)?;
        deliver(&mut second, Delivery::Advance(entry), Shape::Wait).map_err(TestCaseError::fail)?;
        second.tick_all()?;
        let fences = scheduled_fences(&db.events_for_run_full(TRACE_RUN)?);
        prop_assert_eq!(fences.len(), 3, "the wait must release the third action");
        prop_assert!(
            fences.windows(2).all(|pair| pair[0] < pair[1]),
            "every fence must exceed all earlier ones, got {:?}",
            fences
        );
        complete_pending_action(&mut second, 4)?;
        prop_assert_eq!(second.counters_snapshot().runs_completed, 1);
        Ok(())
    })
}

fn complete_pending_action(runtime: &mut Runtime, step: u64) -> TestCaseResult {
    let ticket = runtime
        .lookup_pending_action_ticket(TRACE_RUN, step)
        .ok_or_else(|| TestCaseError::fail(format!("no pending action at step {step}")))?;
    deliver(runtime, Delivery::Complete(ticket), Shape::Action).map_err(TestCaseError::fail)?;
    runtime.tick_all()?;
    Ok(())
}
