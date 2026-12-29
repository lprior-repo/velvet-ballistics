use crate::journal::StorageRuntimeJournal;
use crate::runtime::batch_port;
use crate::runtime::completion_observation::CompletionObservationSlot;
use crate::runtime::power;
use crate::runtime::tlc_paths::{Check, replay};
use std::sync::atomic::{AtomicBool, Ordering};
use vb_core::workflow::CompiledRetryPolicy;
use vb_storage::{FjallJournal, JournalEvent};

const RUN: RunId = RunId::new(97_201);
const ACTION: ActionId = ActionId::new(0);

/// A journal that refuses rows still takes these when they come alone. The result of
/// an action does; its failure must not, because the retry belongs to the same batch.
fn passes_alone(events: &[RuntimeJournalEvent]) -> bool {
    matches!(
        events,
        [RuntimeJournalEvent::ActionFailed { .. }
            | RuntimeJournalEvent::ActionCompletedEnvelope { .. }
            | RuntimeJournalEvent::Resumed { .. }]
    )
}

struct Server {
    dir: tempfile::TempDir,
    db: Arc<FjallJournal>,
    runtime: Runtime,
    refuse: Arc<AtomicBool>,
    replaced: Option<ActionTicket>,
    /// Every ticket that was handed out, in the order of the attempts.
    handed: Vec<ActionTicket>,
    clock: (Instant, u64),
}

fn retried_action(delay_ms: u64) -> Check<vb_core::CompiledWorkflow> {
    let mut parts = action_then_finish_workflow().ok_or("workflow")?.to_parts();
    let action = parts.nodes.first_mut().ok_or("no action")?;
    action.kind = CompiledNodeKind::Do {
        action: ACTION,
        input: SlotIdx::ZERO,
    };
    action.retry = Some(CompiledRetryPolicy {
        max_attempts: 3,
        delay_ms,
    });
    parts.digest = WorkflowDigest::from_bytes([0; 32]);
    parts.digest = WorkflowDigest::from_bytes(blake3::hash(&postcard::to_allocvec(&parts)?).into());
    Ok(vb_core::CompiledWorkflow::try_from_parts(parts)?)
}

fn open(dir: &tempfile::TempDir, refuse: &Arc<AtomicBool>) -> Check<(Arc<FjallJournal>, Runtime)> {
    let db = Arc::new(FjallJournal::open(dir.path(), None)?);
    let refuse = refuse.clone();
    let journal = batch_port::intercept(&db, move |inner: &StorageRuntimeJournal, events, seq| {
        if refuse.load(Ordering::SeqCst) && !passes_alone(events) {
            return Err(RuntimeError::JournalFull { capacity: 0 });
        }
        inner.append_sequenced_batch(events, seq)
    });
    let config = ShardConfig {
        policy: RuntimePolicy::Strict,
        ..runtime_config()
    };
    Ok((db, Runtime::new(NonZeroUsize::MIN, config, journal)?))
}

fn first_attempt(delay_ms: u64) -> Check<Server> {
    let workflow = retried_action(delay_ms)?;
    let contract = ActionContract {
        required_capabilities: Box::default(),
        ..action_contract(ACTION, 1, 1)
    };
    let dir = tempfile::tempdir()?;
    let refuse = Arc::new(AtomicBool::new(false));
    let (db, mut runtime) = open(&dir, &refuse)?;
    let clock = (Instant::now(), 1_000);
    with_test_time(clock.0, Some(clock.1), || -> Check {
        vb_storage::submit_artifact_with_contracts(
            &db,
            &workflow,
            RuntimePolicy::Strict,
            std::slice::from_ref(&contract),
        )?;
        runtime.submit_direct_with_inputs_grants_and_contracts(
            RUN,
            workflow,
            Box::from([(SlotIdx::ZERO, SlotValue::I64(42))]),
            CapabilitySet::empty(),
            Box::from([contract]),
        )?;
        check_assert_eq!(runtime.tick_all(), Ok(true));
        Ok(())
    })?;
    let first = runtime.lookup_pending_action_ticket(RUN, 0);
    Ok(Server {
        dir,
        db,
        runtime,
        refuse,
        replaced: None,
        handed: vec![first.ok_or("no first ticket")?],
        clock,
    })
}

fn restart(server: Server) -> Check<(Server, &'static str)> {
    let Server {
        dir,
        db,
        runtime,
        refuse,
        replaced,
        handed,
        clock,
    } = server;
    drop(runtime);
    power::lose(dir.path(), db)?;
    let (db, mut runtime) = open(&dir, &refuse)?;
    let reply = match runtime.recover_and_resume(RUN) {
        Ok(()) => {
            check_assert_eq!(runtime.tick_all(), Ok(true));
            "Recovered"
        }
        Err(RuntimeError::RecoveryCannotResume { reason }) if reason == "terminal_state" => "Over",
        Err(error) => return Err(error.into()),
    };
    let server = Server {
        dir,
        db,
        runtime,
        refuse,
        replaced,
        handed,
        clock,
    };
    Ok((server, reply))
}

fn report(server: &mut Server, ticket: ActionTicket, succeeds: bool) -> crate::RuntimeResult<()> {
    if !succeeds {
        let failure = ActionFailureCode::Timeout.into();
        return server.runtime.fail_action_from_ipc(ticket, failure);
    }
    let value = SlotValue::I64(99);
    server.runtime.complete_action_from_ipc(
        ticket,
        ActionOutputReady {
            output_slot: SlotIdx::new(1),
            value,
            taint: Taint::Clean,
            encoded_len: encoded_len(&value),
        },
    )
}

/// Ticks once, with the journal refusing every batch when asked to. The caller of
/// the tick is told the result of the run in the tick that ends it, and only then.
fn tick(server: &mut Server, refused: bool) -> Check<&'static str> {
    let live = server.runtime.shards[0].run_state_contains(RUN);
    let failed = server.runtime.counters_snapshot().runs_failed;
    let mut told = [CompletionObservationSlot::default()];
    server.refuse.store(refused, Ordering::SeqCst);
    let outcome = server.runtime.tick_all_observed(&mut told);
    server.refuse.store(false, Ordering::SeqCst);
    let ended = live && !server.runtime.shards[0].run_state_contains(RUN);
    let finished = ended && failed == server.runtime.counters_snapshot().runs_failed;
    check_assert_eq!(told[0].first.is_some(), finished);
    let capture = &server.runtime.shards[0].control.completion_capture;
    check_condition!(!capture.enabled && capture.slot == CompletionObservationSlot::default());
    match outcome.map_err(|error| format!("{error:?}"))?.execution {
        Ok(true) if !refused => Ok("Ok"),
        Err(RuntimeError::JournalFull { .. }) if refused => Ok("Refused"),
        other => Err(format!("unexpected tick {other:?}").into()),
    }
}

/// The ticket that is out is the one that was handed out for its attempt, byte for byte,
/// and the one in the journal. All attempts are one call for the provider.
fn assert_ticket(server: &mut Server, rows: &[JournalEvent]) -> Check {
    let Some(ticket) = server.runtime.lookup_pending_action_ticket(RUN, 0) else {
        return Ok(());
    };
    let attempt = usize::from(ticket.attempt);
    if server.handed.len() < attempt {
        server.handed.push(ticket);
    }
    check_assert_eq!(server.handed.get(attempt - 1), Some(&ticket));
    let stored: Vec<ActionTicket> = rows
        .iter()
        .filter_map(|row| match row {
            JournalEvent::ActionScheduledTicket { ticket, .. } => Some(*ticket),
            _ => None,
        })
        .collect();
    check_assert_eq!(stored, server.handed);
    let first = server.handed.first().ok_or("no first ticket")?;
    let again = ActionTicket {
        attempt: ticket.attempt,
        fencing_token: ticket.fencing_token,
        ..*first
    };
    check_assert_eq!(
        ticket,
        again,
        "an attempt changes only its number and its fence"
    );
    Ok(())
}

fn observe(server: &mut Server, reply: &str) -> Check<String> {
    power::assert_synced(&server.db)?;
    let rows = server.db.events_for_run_full(RUN)?;
    assert_ticket(server, &rows)?;
    let count = |wanted: fn(&JournalEvent) -> bool| rows.iter().filter(|row| wanted(row)).count();
    let failed = count(|row| matches!(row, JournalEvent::RunFailedEvent { .. }));
    let finished = count(|row| matches!(row, JournalEvent::RunFinished { .. }));
    let ticket = server.runtime.lookup_pending_action_ticket(RUN, 0);
    let timer = server.runtime.capture_timer_entry(RUN).is_ok();
    let phase = match (ticket, timer) {
        (Some(ticket), false) => {
            check_assert_eq!(ticket.fencing_token, u64::from(ticket.attempt));
            format!("Acting{}", ticket.attempt)
        }
        (None, true) => "Waiting".to_owned(),
        (None, false) if failed > 0 => "Failed".to_owned(),
        (None, false) if finished > 0 => "Finished".to_owned(),
        (None, false) if server.runtime.shards[0].run_state_contains(RUN) => "Done".to_owned(),
        other => return Err(format!("ticket and timer {other:?}").into()),
    };
    Ok(format!(
        "{reply}|{phase}|{}{}{}{}{}{failed}{finished}",
        count(|row| matches!(row, JournalEvent::ActionFailedEvent { .. })),
        count(|row| matches!(row, JournalEvent::ActionCompletedEnvelope { .. })),
        count(|row| matches!(row, JournalEvent::RetryTimerScheduled { .. })),
        count(|row| matches!(row, JournalEvent::WaitResolvedEvent { .. })),
        count(|row| matches!(row, JournalEvent::ActionScheduledTicket { .. })),
    ))
}

fn step(mut server: Server, op: &str) -> Check<(Server, String)> {
    if op == "expire" {
        server.clock.0 += Duration::from_millis(101);
        server.clock.1 += 101;
    }
    let (instant, wall) = server.clock;
    with_test_time(instant, Some(wall), || {
        let ticket = server.runtime.lookup_pending_action_ticket(RUN, 0);
        let reply = match op {
            "expire" => "-",
            "tick" | "refuse-tick" => tick(&mut server, op == "refuse-tick")?,
            "fail" | "refuse-fail" | "complete" => {
                let ticket = ticket.ok_or("no ticket")?;
                report(&mut server, ticket, op == "complete")?;
                let reply = tick(&mut server, op == "refuse-fail")?;
                if op == "fail" {
                    server.replaced = Some(ticket);
                }
                reply
            }
            "refuse-end" => {
                let ticket = ticket.ok_or("no ticket")?;
                report(&mut server, ticket, true)?;
                check_assert_eq!(tick(&mut server, true)?, "Refused");
                server.replaced = Some(ticket);
                "Half"
            }
            "resume" | "poke" | "refuse-resume" => {
                server.runtime.resume_run(RUN)?;
                tick(&mut server, op == "refuse-resume")?
            }
            "late" => {
                let ticket = server.replaced.ok_or("no replaced ticket")?;
                check_condition!(report(&mut server, ticket, true).is_err());
                check_condition!(report(&mut server, ticket, false).is_err());
                "Late"
            }
            "crash" => {
                let (restarted, reply) = restart(server)?;
                server = restarted;
                reply
            }
            _ => return Err("unknown operation".into()),
        };
        let trace = server.runtime.drain_trace();
        let traced = |wanted: fn(&TraceEvent) -> bool| trace.iter().filter(|e| wanted(e)).count();
        let failures = traced(|event| {
            let code = ActionFailureCode::Timeout;
            matches!(event, TraceEvent::ActionFailed { run: RUN, step: StepIdx::ZERO, code: seen } if *seen == code)
        });
        let results = traced(|event| matches!(event, TraceEvent::ActionCompleted { run: RUN, .. }));
        check_assert_eq!(failures, usize::from(op == "fail"), "{op}");
        check_assert_eq!(
            results,
            usize::from(matches!(op, "complete" | "refuse-end")),
            "{op}"
        );
        let seen = observe(&mut server, reply)?;
        Ok((server, seen))
    })
}

#[test]
fn recovered_delay_advances_attempt_and_fence_together() -> Check {
    let server = first_attempt(100)?;
    let first = *server.handed.first().ok_or("no first ticket")?;
    let (server, _) = step(server, "fail")?;
    let (server, _) = step(server, "crash")?;
    let (server, _) = step(server, "expire")?;
    let (server, seen) = step(server, "tick")?;
    check_assert_eq!(seen, "Ok|Acting2|1011200");
    let retry = ActionTicket {
        attempt: 2,
        fencing_token: 2,
        ..first
    };
    check_assert_eq!(server.handed, [first, retry]);
    let (server, _) = step(server, "late")?;
    check_assert_eq!(
        server.runtime.lookup_pending_action_ticket(RUN, 0),
        Some(retry)
    );
    Ok(())
}

#[test]
fn delayed_retry_replays_every_tlc_path() -> Check {
    let rows = include_str!("../../tests/fixtures/delayed_retry.txt");
    let walked = replay(
        rows,
        || Ok(None),
        |server: Option<Server>, op| {
            let (server, op) = match (server, op.split_once(':')) {
                (Some(server), None) => (server, op),
                (None, Some(("wait", op))) => (first_attempt(100)?, op),
                (None, Some(("now", op))) => (first_attempt(0)?, op),
                _ => return Err("path without a case".into()),
            };
            step(server, op).map(|(server, seen)| (Some(server), seen))
        },
    )?;
    check_assert_eq!(walked, 577);
    Ok(())
}

/// The shard refuses the queued recovery of a run that waits for its retry, because it has
/// no capacity left. Nothing of the run stays, and a later recovery finds it as it was.
#[test]
fn a_refused_queued_recovery_leaves_nothing_behind() -> Check {
    let first = first_attempt(100)?;
    let ticket = first
        .runtime
        .lookup_pending_action_ticket(RUN, 0)
        .ok_or("no ticket")?;
    let (server, seen) = step(first, "fail")?;
    check_assert_eq!(seen, "Ok|Waiting|1010100");
    let Server {
        dir,
        db,
        runtime,
        refuse,
        clock,
        ..
    } = server;
    drop(runtime);
    drop(db);
    let (_db, runtime) = open(&dir, &refuse)?;
    with_test_time(clock.0, Some(clock.1), || {
        refuse_then_recover(runtime, ticket)
    })
}

fn refuse_then_recover(mut runtime: Runtime, ticket: ActionTicket) -> Check {
    runtime.set_shard_aggregate_capacity(0, capacity(0))?;
    runtime.recover_and_resume(RUN)?;
    let refused = RuntimeError::ResourceQuotaExceeded {
        resource: "max_active_runs",
        requested: 1,
        available: 0,
    };
    check_assert_eq!(runtime.tick_all(), Err(refused));
    let shard = &runtime.shards[0];
    let other = ActionTicket {
        idempotency_key: 7,
        ..ticket
    };
    check_assert_eq!(shard.fencing_tokens.retried_key(&other), 7);
    check_condition!(shard.fencing_tokens.accepts(RUN, ticket.fencing_token + 1));
    check_condition!(!shard.knows_run(RUN));
    check_assert_eq!(shard.journal_seq_get(RUN), None);
    check_assert_eq!(shard.charged_quotas.len(), 0);
    check_assert_eq!(runtime.global_cost_usage(), 0);
    runtime.set_shard_aggregate_capacity(0, capacity(1))?;
    runtime.recover_and_resume(RUN)?;
    check_assert_eq!(runtime.tick_all(), Ok(true));
    check_assert_eq!(runtime.capture_timer_entry(RUN).map(|_| ()), Ok(()));
    let shard = &runtime.shards[0];
    check_assert_eq!(
        shard.fencing_tokens.retried_key(&other),
        ticket.idempotency_key
    );
    Ok(())
}
