#[test]
fn terminal_rollback_replays_every_tlc_outcome() -> Check {
    let mut observed = String::new();
    for prior in [false, true] {
        for accept in [true, false] {
            let mut server = first_attempt(50)?;
            let (at, wall) = server.clock;
            let row = with_test_time(at, Some(wall), || retry(&mut server, prior, accept))?;
            observed.push_str(&row);
        }
    }
    check_assert_eq!(
        observed,
        include_str!("../../tests/fixtures/terminal_rollback.tsv")
    );
    Ok(())
}

fn retry(server: &mut Server, prior: bool, accept: bool) -> Check<String> {
    let runtime = &mut server.runtime;
    let first = runtime
        .lookup_pending_action_ticket(RUN, 0)
        .ok_or("ticket")?;
    runtime.fail_action(first, ActionFailureCode::Rejected.into())?;
    runtime.tick_all()?;
    let rows = server.db.events_for_run_full(RUN)?;
    let Some(JournalEvent::RetryCheckpoint { payload, seq, .. }) = rows.last() else {
        return Err("no durable checkpoint".into());
    };
    if !prior {
        // Same durable checkpoint, fresh shard without a cached terminal.
        let journal = runtime.shard_for_test(RUN)?.journal.clone();
        let config = ShardConfig {
            policy: RuntimePolicy::Strict,
            ..runtime_config()
        };
        *runtime = Runtime::new(NonZeroUsize::MIN, config, journal)?;
    }
    if accept {
        runtime.shard_for_test(RUN)?.journal =
            StorageRuntimeJournal::shared_strict(server.db.clone());
    }
    let next = vb_storage::EventSeq::new(seq.get().checked_add(1).ok_or("overflow")?);
    // These are admission controls, not additional TLC outcomes. One copy of
    // the common first-attempt history suffices for the malformed journal.
    if prior && !accept {
        check_wrong_predecessor(&rows)?;
    }
    let checkpoint = crate::run_checkpoint::decode_checkpoint_payload(payload)?;
    check_assert_eq!(
        runtime.recover_retry(RUN, checkpoint.clone(), *seq),
        Err(RuntimeError::Recovery {
            error: "retry next_seq does not match durable RetryCheckpoint position".into(),
        })
    );
    check_assert_eq!(runtime.shard_status(0)?.command_queue_depth, 0);
    check_assert_eq!(
        runtime.shard_for_test(RUN)?.terminal_runs_contains(RUN),
        prior
    );
    check_assert_eq!(server.db.events_for_run_full(RUN)?, rows);
    runtime.recover_retry(RUN, checkpoint, next)?;
    check_assert_eq!(runtime.shard_status(0)?.command_queue_depth, 1);
    check_assert_eq!(
        runtime.shard_for_test(RUN)?.terminal_runs_contains(RUN),
        prior
    );
    outcome(server, prior, &rows, next)
}

fn outcome(
    server: &mut Server,
    prior: bool,
    rows: &[JournalEvent],
    next: vb_storage::EventSeq,
) -> Check<String> {
    let phase = match server.runtime.tick_all() {
        Ok(true) => {
            assert_published(server, rows, next)?;
            "accepted"
        }
        Err(RuntimeError::UnsupportedOperation {
            operation: "runtime_journal_attempt_append",
        }) => {
            check_assert_eq!(server.db.events_for_run_full(RUN)?, rows);
            if prior {
                assert_terminal_retry_state(server, rows)?;
            }
            "refused"
        }
        other => return Err(format!("unexpected retry result: {other:?}").into()),
    };
    let marker = server
        .runtime
        .shard_for_test(RUN)?
        .terminal_runs_contains(RUN);
    let ticket = server
        .runtime
        .lookup_pending_action_ticket(RUN, 0)
        .is_some();
    Ok(format!(
        "{}|{phase}|{}|{}\n",
        u8::from(prior),
        u8::from(marker),
        u8::from(ticket)
    ))
}

fn assert_published(server: &Server, rows: &[JournalEvent], next: vb_storage::EventSeq) -> Check {
    let first = *server.handed.first().ok_or("missing original ticket")?;
    // Operator retry advances the run and fence, not the action attempt.
    let ticket = ActionTicket {
        run_attempt: 2,
        attempt: 1,
        fencing_token: 2,
        idempotency_key: vb_core::action::compute_step_action_key(
            RUN,
            2,
            StepIdx::ZERO,
            first.seq,
            ACTION,
        ),
        ..first
    };
    check_assert_eq!(
        server.runtime.lookup_pending_action_ticket(RUN, 0),
        Some(ticket)
    );
    let mut expected = rows.to_vec();
    expected.push(JournalEvent::StepStarted {
        run: RUN,
        seq: next,
        step: StepIdx::ZERO,
        attempt: 2,
    });
    expected.push(retry_schedule(ticket, next)?);
    check_assert_eq!(server.db.events_for_run_full(RUN)?, expected);
    Ok(())
}

fn retry_schedule(ticket: ActionTicket, started: vb_storage::EventSeq) -> Check<JournalEvent> {
    let contract = ActionContract {
        required_capabilities: Box::default(),
        ..action_contract(ACTION, 1, 1)
    };
    Ok(JournalEvent::ActionScheduledTicket {
        run: RUN,
        seq: vb_storage::EventSeq::new(started.get().checked_add(1).ok_or("overflow")?),
        ticket,
        input: SlotIdx::ZERO,
        output: SlotIdx::new(1),
        action_abi_digest: crate::recovery::action_contract_abi_digest(&contract)?,
    })
}

// Keep the checkpoint bytes and matching failure, but place the same checkpoint
// one row later. Its successor is correct, only its predecessor claim is stale.
fn check_wrong_predecessor(rows: &[JournalEvent]) -> Check {
    let mut misplaced = rows.last().ok_or("missing checkpoint")?.clone();
    let JournalEvent::RetryCheckpoint { seq, payload, .. } = &mut misplaced else {
        return Err("expected checkpoint".into());
    };
    let checkpoint = crate::run_checkpoint::decode_checkpoint_payload(payload)?;
    *seq = vb_storage::EventSeq::new(seq.get().checked_add(1).ok_or("overflow")?);
    let next = vb_storage::EventSeq::new(seq.get().checked_add(1).ok_or("overflow")?);
    let dir = tempfile::tempdir()?;
    let (db, runtime) = open(&dir, &Arc::new(AtomicBool::new(false)))?;
    db.append_strict_batch(rows)?;
    db.append_strict(&misplaced)?;
    let before = db.events_for_run_full(RUN)?;
    check_assert_eq!(before.last(), Some(&misplaced));
    check_assert_eq!(
        runtime.recover_retry(RUN, checkpoint, next),
        Err(RuntimeError::Recovery {
            error: "retry checkpoint prior_seq does not match durable RetryCheckpoint position"
                .into(),
        })
    );
    check_assert_eq!(runtime.shard_status(0)?.command_queue_depth, 0);
    check_assert_eq!(db.events_for_run_full(RUN)?, before);
    Ok(())
}
