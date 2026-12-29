// `specs/tla/ActionCalls.tla`, path by path, on a strict runtime over Fjall: a loop with a
// retried action and a retried handler, restarts, and a run that an older release began.
use crate::journal::StorageRuntimeJournal;
use crate::runtime::power;
use crate::runtime::tlc_paths::{Check, replay};
use vb_core::action::{action_ticket_has_valid_key, compute_action_idempotency_key};
use vb_core::workflow::{CompiledRetryPolicy, ErrorRouting, node};
use vb_storage::{FjallJournal, JournalEvent as J};

const RUN: RunId = RunId::new(97_401);
const ACTION: ActionId = ActionId::new(0);
/// The step of the action. Its handler is the next one.
const FIRST: u16 = 2;
const DELAY_MS: u64 = 100;
const ADMISSION_ROWS: usize = 4;

struct Server {
    dir: tempfile::TempDir,
    db: Arc<FjallJournal>,
    runtime: Runtime,
    workflow: vb_core::CompiledWorkflow,
    /// Every ticket that was handed out.
    handed: Vec<ActionTicket>,
    clock: (Instant, u64),
    /// An older release still runs it. The engine stands in for that release, which numbers
    /// the attempts in its own way.
    older: bool,
}

fn action(index: u16, output: u16, delay_ms: u64) -> vb_core::workflow::CompiledNode {
    let mut action = node(
        StepIdx::new(index),
        CompiledNodeKind::Do {
            action: ACTION,
            input: SlotIdx::ZERO,
        },
        Some(SlotIdx::new(output)),
        Some(StepIdx::new(4)),
    );
    action.retry = Some(CompiledRetryPolicy {
        max_attempts: 2,
        delay_ms,
    });
    action
}

fn workflow(delay_ms: u64, passes: u16) -> Check<vb_core::CompiledWorkflow> {
    let (step, slot) = (StepIdx::new, SlotIdx::new);
    let set = CompiledNodeKind::SetConst {
        value: ConstIdx::new(0),
    };
    let start = CompiledNodeKind::RepeatStart {
        max_attempts: passes.into(),
        body: step(FIRST),
        done: step(5),
    };
    let check = CompiledNodeKind::RepeatCheck {
        attempt_slot: slot(1),
        done: step(5),
    };
    let finish = CompiledNodeKind::Finish {
        result: SlotIdx::ZERO,
    };
    let mut first = action(FIRST, 2, delay_ms);
    first.routing.error = ErrorRouting::Handler {
        handler: step(FIRST + 1),
        error_slot: None,
    };
    let mut parts = action_then_finish_workflow().ok_or("parts")?.to_parts();
    parts.nodes = Box::from([
        node(step(0), set, Some(slot(0)), Some(step(1))),
        node(step(1), start, Some(slot(1)), None),
        first,
        action(FIRST + 1, 3, delay_ms),
        node(step(4), check, Some(slot(1)), Some(step(FIRST))),
        node(step(5), finish, None, None),
    ]);
    parts.constants = Box::from([ConstValue::I64(10)]);
    parts.slot_count = 4;
    parts.input_slots = Box::from([]);
    parts.digest = WorkflowDigest::from_bytes([0; 32]);
    parts.digest = WorkflowDigest::from_bytes(blake3::hash(&postcard::to_allocvec(&parts)?).into());
    Ok(vb_core::CompiledWorkflow::try_from_parts(parts)?)
}

fn contract() -> ActionContract {
    ActionContract {
        required_capabilities: Box::default(),
        ..action_contract(ACTION, 1, 1)
    }
}

/// A power loss is a cut behind the last recorded sync here, so the journals may stand in memory.
fn directory() -> Check<tempfile::TempDir> {
    Ok(match tempfile::tempdir_in("/dev/shm") {
        Ok(dir) => dir,
        Err(_) => tempfile::tempdir()?,
    })
}

fn open(dir: &tempfile::TempDir) -> Check<(Arc<FjallJournal>, Runtime)> {
    let db = Arc::new(FjallJournal::open(dir.path(), None)?);
    let config = ShardConfig {
        policy: RuntimePolicy::Strict,
        ..runtime_config()
    };
    let journal = StorageRuntimeJournal::shared_strict(db.clone());
    Ok((db, Runtime::new(NonZeroUsize::MIN, config, journal)?))
}

fn accept(db: &FjallJournal, workflow: &vb_core::CompiledWorkflow) -> Check {
    let contracts = [contract()];
    vb_storage::submit_artifact_with_contracts(db, workflow, RuntimePolicy::Strict, &contracts)?;
    Ok(())
}

fn first_call(delay_ms: u64, older: bool) -> Check<Server> {
    let passes = if older && delay_ms == 0 { 3 } else { 2 };
    let (workflow, dir) = (workflow(delay_ms, passes)?, directory()?);
    let (db, mut runtime) = open(&dir)?;
    let clock = (Instant::now(), 1_000);
    accept(&db, &workflow)?;
    with_test_time(clock.0, Some(clock.1), || -> Check {
        runtime.submit_direct_with_inputs_grants_and_contracts(
            RUN,
            workflow.clone(),
            Box::from([]),
            CapabilitySet::empty(),
            Box::from([contract()]),
        )?;
        check_assert_eq!(runtime.tick_all(), Ok(true));
        Ok(())
    })?;
    let mut server = Server {
        dir,
        db,
        runtime,
        workflow,
        handed: Vec::new(),
        clock,
        older,
    };
    server.handed = scheduled(&server.db.events_for_run_full(RUN)?);
    check_assert_eq!(server.handed.len(), 1);
    Ok(server)
}

fn restart(server: Server) -> Check<Server> {
    let Server {
        dir, db, runtime, ..
    } = server;
    drop(runtime);
    power::lose(dir.path(), db)?;
    let (db, mut runtime) = open(&dir)?;
    runtime.recover_and_resume(RUN)?;
    check_assert_eq!(runtime.tick_all(), Ok(true));
    Ok(Server {
        dir,
        db,
        runtime,
        ..server
    })
}

/// How a release that counted the attempts of a step for the whole run numbered them.
#[derive(Default)]
struct OlderNumbers {
    /// By step: the last call, its attempt, and what the older release called that attempt.
    reached: std::collections::BTreeMap<StepIdx, (SeqNo, u16, u16)>,
}

impl OlderNumbers {
    fn schedule(&mut self, ticket: ActionTicket) -> u16 {
        let before = self.reached.get(&ticket.step).copied();
        let number = match before {
            Some((seq, _, number)) if seq == ticket.seq => number + 1,
            Some((_, _, number)) => number,
            None => 1,
        };
        let last = (ticket.seq, ticket.attempt, number);
        self.reached.insert(ticket.step, last);
        number
    }

    fn last(&self, step: StepIdx) -> Check<u16> {
        Ok(self
            .reached
            .get(&step)
            .ok_or("a result without a ticket")?
            .2)
    }
}

/// The tickets as an older release wrote them.
fn older_tickets(tickets: &[ActionTicket]) -> Vec<ActionTicket> {
    let mut numbers = OlderNumbers::default();
    let mut number = |ticket: &ActionTicket| older(*ticket, numbers.schedule(*ticket));
    tickets.iter().map(&mut number).collect()
}

/// The ticket as a release without the step in its keys made it.
fn older(ticket: ActionTicket, attempt: u16) -> ActionTicket {
    let ActionTicket {
        run,
        run_attempt,
        seq,
        action,
        ..
    } = ticket;
    ActionTicket {
        idempotency_key: compute_action_idempotency_key(run, run_attempt, seq, action),
        attempt,
        ..ticket
    }
}

fn older_row(mut row: J, numbers: &mut OlderNumbers) -> Check<J> {
    match &mut row {
        J::ActionScheduledTicket { ticket, .. } => {
            *ticket = older(*ticket, numbers.schedule(*ticket));
        }
        J::ActionCompletedEnvelope { ticket, .. } => {
            *ticket = older(*ticket, numbers.last(ticket.step)?);
        }
        J::ActionFailedEvent { step, attempt, .. } => *attempt = numbers.last(*step)?,
        J::RetryTimerScheduled { timer, .. } => {
            let failed = numbers.last(timer.failed_ticket.step)?;
            timer.failed_ticket = older(timer.failed_ticket, failed);
            timer.next_attempt = failed + 1;
            timer.checkpoint = older_checkpoint(&timer.checkpoint, numbers, timer.failed_ticket)?;
            timer.checkpoint_digest = blake3::hash(&timer.checkpoint).into();
        }
        J::RunAdmissionBudget { budget, .. } => *budget = older_limits(*budget),
        _ => {}
    }
    Ok(row)
}

/// It counted each of the two action steps once, however often the loop runs them.
fn older_limits(budget: vb_core::AggregateResourceBudget) -> vb_core::AggregateResourceBudget {
    let required = (budget.max_action_tickets, budget.max_cost_units);
    assert!(matches!(required, (4, 16) | (6, 24)));
    vb_core::AggregateResourceBudget {
        max_action_tickets: 2,
        max_cost_units: 8,
        ..budget
    }
}

fn older_checkpoint(
    payload: &[u8],
    numbers: &OlderNumbers,
    failed: ActionTicket,
) -> Check<Vec<u8>> {
    let mut checkpoint = crate::run_checkpoint::decode_checkpoint_payload(payload)?;
    for (step, (_, _, number)) in &numbers.reached {
        checkpoint.action_attempts[step.as_usize()] = *number;
    }
    checkpoint.action_attempts[failed.step.as_usize()] = failed.attempt + 1;
    let admission = checkpoint.admission.take().ok_or("admission")?;
    let budget = admission.budget().ok_or("budget")?;
    checkpoint.admission = Some(admission.with_attached_budget(older_limits(budget)));
    Ok(postcard::to_allocvec(&checkpoint)?)
}

/// The same history with other rows, on a disk of its own.
fn rewritten(
    server: &Server,
    change: impl FnMut(J) -> Check<J>,
) -> Check<(tempfile::TempDir, FjallJournal)> {
    let rows = server.db.events_for_run_full(RUN)?;
    let inputs = server.db.run_inputs(RUN)?.ok_or("inputs")?;
    let rows: Vec<J> = rows.into_iter().map(change).collect::<Check<_>>()?;
    let (admission, rest) = rows.split_at(ADMISSION_ROWS);
    let dir = directory()?;
    let db = FjallJournal::open(dir.path(), None)?;
    accept(&db, &server.workflow)?;
    let strict = vb_storage::DurabilityProfile::Strict;
    db.append_runtime_admission_batch(admission, &inputs, strict)?;
    db.append_strict_batch(rest)?;
    Ok((dir, db))
}

/// This release takes over the history as the older one wrote it.
fn upgrade(server: Server) -> Check<Server> {
    let mut numbers = OlderNumbers::default();
    let (dir, db) = rewritten(&server, |row| older_row(row, &mut numbers))?;
    let handed = older_tickets(&server.handed);
    restart(Server {
        dir,
        db: Arc::new(db),
        handed,
        older: false,
        ..server
    })
}

fn scheduled(rows: &[J]) -> Vec<ActionTicket> {
    let ticket = |row: &J| match row {
        J::ActionScheduledTicket { ticket, .. } => Some(*ticket),
        _ => None,
    };
    rows.iter().filter_map(ticket).collect()
}

fn pending(server: &Server) -> Option<ActionTicket> {
    [FIRST, FIRST + 1].iter().find_map(|step| {
        server
            .runtime
            .lookup_pending_action_ticket(RUN, u64::from(*step))
    })
}

fn settle(server: &mut Server, succeeds: bool) -> Check {
    let ticket = pending(server).ok_or("no ticket")?;
    if succeeds {
        let value = SlotValue::I64(7);
        let output = ActionOutputReady {
            output_slot: SlotIdx::new(ticket.step.get()),
            value,
            taint: Taint::Clean,
            encoded_len: encoded_len(&value),
        };
        server.runtime.complete_action_from_ipc(ticket, output)?;
    } else {
        let mut failure = vb_core::ActionFailure::from(ActionFailureCode::Timeout);
        let numbered = older_tickets(&server.handed);
        let number = numbered.last().map_or(0, |last| last.attempt);
        if server.older && number == ticket.capacity {
            // It has no attempt left, whatever the engine still has.
            failure.retry_policy = vb_core::action::RetryPolicy::NonRetryable;
        }
        server.runtime.fail_action_from_ipc(ticket, failure)?;
    }
    check_assert_eq!(server.runtime.tick_all(), Ok(true));
    Ok(())
}

/// `phase|step.seq.attempt|the first call with the same key, for each ticket|tickets|cost`
fn observe(server: &mut Server) -> Check<String> {
    power::assert_synced(&server.db)?;
    let rows = server.db.events_for_run_full(RUN)?;
    let journal = scheduled(&rows);
    // Nothing that was handed out may change, whatever happened to the server.
    check_assert_eq!(
        journal.get(..server.handed.len()),
        Some(server.handed.as_slice())
    );
    server.handed.clone_from(&journal);
    for (ticket, fence) in journal.iter().zip(1_u64..) {
        let expected = ActionTicket {
            run: RUN,
            action: ACTION,
            run_attempt: 1,
            capacity: 2,
            fencing_token: fence,
            ..*ticket
        };
        check_assert_eq!(*ticket, expected);
        check_condition!(action_ticket_has_valid_key(*ticket));
    }
    let last = *journal.last().ok_or("no ticket was written")?;
    let written = if server.older {
        older_tickets(&journal)
    } else {
        journal.clone()
    };
    let number = written.last().map_or(0, |last| last.attempt);
    let out = pending(server);
    let timer = server.runtime.capture_timer_entry(RUN).is_ok();
    let shard = &server.runtime.shards[0];
    if let Some(state) = shard.run_state_get(RUN) {
        let reserved = state
            .admission
            .as_ref()
            .and_then(|it| it.budget())
            .ok_or("budget")?;
        check_condition!(state.journal_bytes_written < reserved.max_journal_bytes_total / 100);
    }
    let over = |wanted: fn(&J) -> bool| rows.iter().any(wanted);
    let phase = match (out, timer, shard.run_state_contains(RUN)) {
        (Some(ticket), false, true) => {
            check_assert_eq!(ticket, last);
            "Acting"
        }
        (None, true, true) => "Waiting",
        (None, false, false) if over(|row| matches!(row, J::RunFinished { .. })) => "Finished",
        (None, false, false) if over(|row| matches!(row, J::RunFailedEvent { .. })) => "Failed",
        other => return Err(format!("ticket, timer, run {other:?}").into()),
    };
    // Nothing that comes late for an attempt before the last ends the call that is out.
    for late in journal.iter().filter(|late| **late != last) {
        let failure = ActionFailureCode::Timeout.into();
        check_condition!(server.runtime.fail_action_from_ipc(*late, failure).is_err());
    }
    let out = out.map_or("-".to_owned(), |ticket| {
        let step = ticket.step.get() - FIRST + 1;
        // The engine numbers calls by the steps it took. The model counts those numbers.
        let numbers: std::collections::BTreeSet<_> = journal.iter().map(|it| it.seq).collect();
        let place = numbers.iter().position(|seq| *seq == ticket.seq);
        format!("{step}.{}.{number}", place.unwrap_or(usize::MAX))
    });
    let same = |ticket: &ActionTicket| {
        let first = |other: &ActionTicket| other.idempotency_key == ticket.idempotency_key;
        written.iter().position(first).map_or(0, |at| at + 1)
    };
    let classes: String = written.iter().map(|it| same(it).to_string()).collect();
    let counted = if shard.run_state_contains(RUN) {
        // Counting the last ticket once more changes nothing.
        let issued = shard.fencing_tokens.issued_with(&last);
        format!("{}|{}", issued.tickets, issued.cost)
    } else {
        "-".to_owned()
    };
    Ok(format!("{phase}|{out}|{classes}|{counted}"))
}

fn step(mut server: Server, op: &str) -> Check<(Server, String)> {
    if op == "fire" {
        server.clock.0 += Duration::from_millis(DELAY_MS + 1);
        server.clock.1 += DELAY_MS + 1;
    }
    let (instant, wall) = server.clock;
    with_test_time(instant, Some(wall), || {
        match op {
            "complete" | "fail" => settle(&mut server, op == "complete")?,
            "fire" => check_assert_eq!(server.runtime.tick_all(), Ok(true)),
            "crash" => server = restart(server)?,
            "upgrade" => server = upgrade(server)?,
            _ => return Err("unknown operation".into()),
        }
        let seen = observe(&mut server)?;
        Ok((server, seen))
    })
}

#[test]
fn delayed_retry_keeps_its_attempt_across_both_restart_boundaries() -> Check {
    let (server, _) = step(first_call(DELAY_MS, false)?, "complete")?;
    let failed = pending(&server).ok_or("second pass missing")?;
    let (server, _) = step(server, "fail")?;
    let (server, waiting) = step(server, "crash")?;
    check_assert_eq!(waiting, "Waiting|-|12|2|2");
    let (server, fired) = step(server, "fire")?;
    check_assert_eq!(fired, "Acting|1.1.2|122|2|3");
    let retry = pending(&server).ok_or("delayed retry missing")?;
    check_assert_eq!(retry.attempt, 2);
    check_assert_eq!(retry.seq, failed.seq);
    check_assert_eq!(retry.idempotency_key, failed.idempotency_key);
    let (server, recovered) = step(server, "crash")?;
    check_assert_eq!(recovered, fired);
    check_assert_eq!(pending(&server), Some(retry));
    let (_, done) = step(server, "complete")?;
    check_assert_eq!(done, "Finished|-|122|-");
    Ok(())
}

#[test]
fn action_calls_replay_every_tlc_path() -> Check {
    let walked = replay(
        include_str!("../../tests/fixtures/action_calls.txt"),
        || Ok(None),
        |server: Option<Server>, op| {
            let (server, op) = match (server, op.split_once(':')) {
                (Some(server), None) => (server, op),
                (None, Some(("new-wait", op))) => (first_call(DELAY_MS, false)?, op),
                (None, Some(("new-now", op))) => (first_call(0, false)?, op),
                (None, Some(("old-wait", op))) => (first_call(DELAY_MS, true)?, op),
                (None, Some(("old-now", op))) => (first_call(0, true)?, op),
                _ => return Err("path without a case".into()),
            };
            step(server, op).map(|(server, seen)| (Some(server), seen))
        },
    )?;
    check_assert_eq!(walked, 1287);
    Ok(())
}

/// Limits that no release wrote for this plan are not raised: the run does not go on.
#[test]
fn a_foreign_record_does_not_go_on_after_a_restart() -> Check {
    let server = first_call(0, false)?;
    let (dir, db) = rewritten(&server, |mut row| {
        if let J::RunAdmissionBudget { budget, .. } = &mut row {
            (budget.max_action_tickets, budget.max_cost_units) = (3, 16);
        }
        Ok(row)
    })?;
    power::lose(dir.path(), Arc::new(db))?;
    let (_db, runtime) = open(&dir)?;
    check_condition!(matches!(
        runtime.recover_and_resume(RUN),
        Err(RuntimeError::RecoveryCannotResume { reason })
            if reason == "admission_budget_insufficient"
    ));
    Ok(())
}

/// Every pass is a call of its own: it has all the attempts of its step, whatever the passes
/// before it used, and nothing that comes late for one pass ends another.
#[test]
fn every_pass_of_a_loop_has_all_its_attempts() -> Check {
    for restarts in [false, true] {
        let mut server = first_call(0, false)?;
        let mut calls = Vec::new();
        for op in ["fail", "complete", "fail"] {
            calls.push(pending(&server).ok_or("no ticket")?);
            (server, _) = step(server, op)?;
            if restarts {
                (server, _) = step(server, "crash")?;
            }
        }
        let last = pending(&server).ok_or("the second pass has no retry")?;
        calls.push(last);
        let tries: Vec<_> = calls.iter().map(|it| (it.step.get(), it.attempt)).collect();
        check_assert_eq!(tries, [(FIRST, 1), (FIRST, 2), (FIRST, 1), (FIRST, 2)]);
        let keys: Vec<_> = calls.iter().map(|it| it.idempotency_key).collect();
        check_condition!(keys[0] == keys[1] && keys[2] == keys[3] && keys[1] != keys[2]);
        check_condition!(calls[1].seq < calls[2].seq);
        let before = server.db.events_for_run_full(RUN)?;
        for late in &calls[..3] {
            let output = ActionOutputReady {
                output_slot: SlotIdx::new(FIRST),
                value: SlotValue::I64(9),
                taint: Taint::Clean,
                encoded_len: encoded_len(&SlotValue::I64(9)),
            };
            check_condition!(
                server
                    .runtime
                    .complete_action_from_ipc(*late, output)
                    .is_err()
            );
            let refused = server
                .runtime
                .fail_action_from_ipc(*late, ActionFailureCode::Timeout.into());
            check_condition!(refused.is_err());
        }
        // Not even with the fence of the ticket that is out.
        for late in &calls[..3] {
            let forged = ActionTicket {
                fencing_token: last.fencing_token,
                ..*late
            };
            check_condition!(
                server
                    .runtime
                    .fail_action_from_ipc(forged, ActionFailureCode::Timeout.into())
                    .is_err()
            );
        }
        let (instant, wall) = server.clock;
        with_test_time(instant, Some(wall), || server.runtime.tick_all())?;
        check_condition!(server.db.events_for_run_full(RUN)? == before);
        check_assert_eq!(pending(&server), Some(last));
        let (server, seen) = step(server, "complete")?;
        check_assert_eq!(seen, "Finished|-|1133|-");
        let rows = server.db.events_for_run_full(RUN)?;
        check_condition!(matches!(rows.last(), Some(J::RunFinished { .. })));
    }
    Ok(())
}

/// What recovery says about a history whose tickets have other numbers than this release wrote.
fn takes(ops: &[&str], change: impl Fn(usize, &mut ActionTicket)) -> Check<bool> {
    let mut server = first_call(0, false)?;
    for op in ops {
        (server, _) = step(server, op)?;
    }
    let mut nth = 0;
    let (dir, db) = rewritten(&server, |mut row| {
        if let J::ActionScheduledTicket { ticket, .. } = &mut row {
            nth += 1;
            change(nth, ticket);
            ticket.idempotency_key = vb_core::action::compute_step_action_key(
                ticket.run,
                ticket.run_attempt,
                ticket.step,
                ticket.seq,
                ticket.action,
            );
        }
        Ok(row)
    })?;
    power::lose(dir.path(), Arc::new(db))?;
    let (_db, runtime) = open(&dir)?;
    let (instant, wall) = server.clock;
    match with_test_time(instant, Some(wall), || runtime.recover_and_resume(RUN)) {
        Ok(()) => Ok(true),
        Err(RuntimeError::Recovery { .. } | RuntimeError::RecoveryCannotResume { .. }) => Ok(false),
        Err(other) => Err(other.into()),
    }
}

#[test]
fn only_a_later_call_may_start_again() -> Check {
    let retried = ["fail", "complete"];
    check_condition!(takes(&retried, |_, _| ())?);
    // The older form: the second pass goes on at the attempt that the first one reached.
    let goes_on = |nth, ticket: &mut ActionTicket| ticket.attempt += u16::from(nth == 3);
    check_condition!(takes(&retried, goes_on)?);
    // The first pass reached one attempt only, so there is nothing to go on from.
    let skips = |nth, ticket: &mut ActionTicket| ticket.attempt += u16::from(nth == 2);
    check_condition!(!takes(&["complete"], skips)?);
    // A retry is no new call.
    let again = |nth, ticket: &mut ActionTicket| ticket.attempt -= u16::from(nth == 2);
    check_condition!(!takes(&["fail"], again)?);
    // The second pass under the number of the first, or under one that the run did not reach.
    let first = |nth, ticket: &mut ActionTicket| {
        if nth == 3 {
            ticket.seq = SeqNo::new(2);
        }
    };
    check_condition!(!takes(&retried, first)?);
    let beyond = |nth, ticket: &mut ActionTicket| {
        if nth == 3 {
            ticket.seq = SeqNo::new(ticket.seq.get() + 1);
        }
    };
    check_condition!(!takes(&retried, beyond)?);
    Ok(())
}

// Measure the actual storage payloads independently of the shard's reservation decision.
fn handler_batch_bytes() -> Check<u64> {
    let (server, _) = step(first_call(0, false)?, "fail")?;
    let before = server.db.events_for_run_full(RUN)?.len();
    let (server, _) = step(server, "fail")?;
    let rows = server.db.events_for_run_full(RUN)?;
    let batch = &rows[before..];
    check_condition!(matches!(
        batch,
        [J::ActionFailedEvent { .. }, J::StepStarted { step, .. }, J::ActionScheduledTicket { .. }]
            if step.get() == FIRST + 1
    ));
    let mut bytes = 0_u64;
    for row in batch {
        bytes += u64::try_from(postcard::to_allocvec(row)?.len())?;
    }
    Ok(bytes)
}

/// A journal budget that cannot hold the failure and the start of the handler ends the run
/// where the action failed. Whatever still fits, no journal ends with the failure alone.
#[test]
fn a_failure_without_room_for_its_handler_ends_the_run() -> Check {
    let mut ends = std::collections::BTreeSet::new();
    let exact = handler_batch_bytes()?;
    for room in (0..500).step_by(20).chain([exact - 1, exact]) {
        let (mut server, _) = step(first_call(0, false)?, "fail")?;
        let before = server.db.events_for_run_full(RUN)?.len();
        let shard = &mut server.runtime.shards[0];
        let state = shard.run_state_get_mut(RUN).ok_or("no run")?;
        let admission = state.admission.take().ok_or("no admission")?;
        let mut limits = admission.budget().ok_or("no budget")?;
        limits.max_journal_bytes_total = state.journal_bytes_written + room;
        state.admission = Some(admission.with_attached_budget(limits));
        let ticket = pending(&server).ok_or("no ticket")?;
        let (instant, wall) = server.clock;
        with_test_time(instant, Some(wall), || -> Check {
            let failure = ActionFailureCode::Timeout.into();
            server.runtime.fail_action_from_ipc(ticket, failure)?;
            server.runtime.tick_all()?;
            Ok(())
        })?;
        let rows = server.db.events_for_run_full(RUN)?;
        let kinds: Vec<&str> = rows[before..]
            .iter()
            .map(|row| match row {
                J::ActionFailedEvent { .. } => "failure",
                J::StepStarted { step, .. } if step.get() == FIRST + 1 => "handler",
                J::ActionScheduledTicket { .. } => "ticket",
                J::RunFailedEvent { .. } => "end",
                J::RetryCheckpoint { .. } => "checkpoint",
                _ => "other",
            })
            .collect();
        let acting = kinds == ["failure", "handler", "ticket"];
        check_assert_eq!(acting, room >= exact, "room={room}, handler needs {exact}");
        check_assert_eq!(pending(&server).is_some(), acting);
        check_assert_eq!(server.runtime.shards[0].run_state_contains(RUN), acting);
        ends.insert(kinds.join(" "));
        let Server {
            dir, db, runtime, ..
        } = server;
        drop(runtime);
        power::lose(dir.path(), db)?;
        let (_db, runtime) = open(&dir)?;
        let product = with_test_time(instant, Some(wall), || runtime.recover_product(RUN))?;
        check_assert_eq!(product.is_resumable(), acting);
        if !acting {
            // The immediate retry is valid even when the budget leaves room only
            // for RunFailed and its checkpoint. Neither ending can be resumed.
            check_assert_eq!(
                product.summary().terminal,
                Some(vb_storage::recovery::RecoveryTerminalState::Failed)
            );
            check_assert_eq!(product.cannot_resume_reason(), Some("terminal_state"));
            check_assert_eq!(
                with_test_time(instant, Some(wall), || runtime.recover_and_resume(RUN)),
                Err(RuntimeError::RecoveryCannotResume {
                    reason: "terminal_state".to_owned(),
                })
            );
        }
    }
    let seen: Vec<&str> = ends.iter().map(String::as_str).collect();
    check_assert_eq!(
        seen,
        [
            "end checkpoint",
            "failure end checkpoint",
            "failure handler ticket"
        ]
    );
    Ok(())
}
