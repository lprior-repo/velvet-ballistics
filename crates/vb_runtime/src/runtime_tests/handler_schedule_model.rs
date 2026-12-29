use crate::journal::StorageRuntimeJournal;
use crate::runtime::batch_port;
use crate::runtime::power;
use crate::runtime::tlc_paths::{Check, replay};
use std::sync::atomic::{AtomicBool, Ordering};
use vb_core::workflow::{ErrorRouting, node};
use vb_storage::{FjallJournal, JournalEvent as J, RunInputsRecord};

const RUN: RunId = RunId::new(97_301);
const ACTION: ActionId = ActionId::new(0);
const HANDLER: StepIdx = StepIdx::new(2);
const ADMISSION_ROWS: usize = 4;

/// What is on disk when a path begins: the rows of a run whose action failed.
struct Seed {
    workflow: vb_core::CompiledWorkflow,
    inputs: RunInputsRecord,
    rows: Vec<J>,
}

struct Server {
    kind: String,
    dir: tempfile::TempDir,
    db: Option<Arc<FjallJournal>>,
    runtime: Option<Runtime>,
    refuse: Arc<AtomicBool>,
    half: Arc<AtomicBool>,
    clock: (Instant, u64),
    handed: Handed,
}

/// The ticket and the question as they were first handed out.
#[derive(Default)]
struct Handed {
    ticket: std::cell::OnceCell<ActionTicket>,
    ask: std::cell::OnceCell<crate::shard::AskTicket>,
}

fn handler(kind: &str) -> Check<CompiledNodeKind> {
    let ask = |timeout: Option<SlotIdx>| CompiledNodeKind::Ask {
        prompt: SlotIdx::ZERO,
        timeout_slot: timeout.into(),
    };
    Ok(match kind {
        "Action" => CompiledNodeKind::Do {
            action: ACTION,
            input: SlotIdx::ZERO,
        },
        "Wait" => CompiledNodeKind::WaitUntil {
            deadline_slot: SlotIdx::ZERO,
        },
        "Ask" => ask(Some(SlotIdx::ZERO)),
        "OpenAsk" => ask(None),
        other => return Err(other.to_owned().into()),
    })
}

/// A constant, an action that fails, its handler, and what follows both.
fn workflow(kind: &str) -> Check<vb_core::CompiledWorkflow> {
    let answered = matches!(kind, "Ask" | "OpenAsk");
    let mut action = node(
        StepIdx::new(1),
        CompiledNodeKind::Do {
            action: ACTION,
            input: SlotIdx::ZERO,
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(4)),
    );
    action.routing.error = ErrorRouting::Handler {
        handler: HANDLER,
        error_slot: None,
    };
    let nodes = [
        node(
            StepIdx::ZERO,
            CompiledNodeKind::SetConst {
                value: ConstIdx::new(0),
            },
            Some(SlotIdx::ZERO),
            Some(StepIdx::new(1)),
        ),
        action,
        node(
            HANDLER,
            handler(kind)?,
            (kind != "Wait").then_some(SlotIdx::new(2)),
            Some(StepIdx::new(3)),
        ),
        node(
            StepIdx::new(3),
            if answered {
                CompiledNodeKind::AskResume {
                    answer: SlotIdx::new(2),
                }
            } else {
                CompiledNodeKind::Nop
            },
            None,
            Some(StepIdx::new(4)),
        ),
        node(
            StepIdx::new(4),
            CompiledNodeKind::Finish {
                result: SlotIdx::ZERO,
            },
            None,
            None,
        ),
    ];
    let mut parts = action_then_finish_workflow().ok_or("parts")?.to_parts();
    parts.nodes = Box::from(nodes);
    parts.constants = Box::from([ConstValue::I64(10)]);
    parts.slot_count = 3;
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

fn open(server: &mut Server) -> Check {
    let db = Arc::new(FjallJournal::open(server.dir.path(), None)?);
    let (refuse, half) = (server.refuse.clone(), server.half.clone());
    let journal = batch_port::intercept(&db, move |inner: &StorageRuntimeJournal, events, seq| {
        let resumed = matches!(events, [RuntimeJournalEvent::Resumed { .. }]);
        if refuse.load(Ordering::SeqCst) && !resumed {
            return Err(RuntimeError::JournalFull { capacity: 0 });
        }
        let ends = events
            .iter()
            .any(|event| matches!(event, RuntimeJournalEvent::RunFinished { .. }));
        if half.load(Ordering::SeqCst) && ends {
            return Err(RuntimeError::JournalFull { capacity: 0 });
        }
        inner.append_sequenced_batch(events, seq)
    });
    let config = ShardConfig {
        policy: RuntimePolicy::Strict,
        ..runtime_config()
    };
    server.runtime = Some(Runtime::new(NonZeroUsize::MIN, config, journal)?);
    server.db = Some(db);
    Ok(())
}

fn empty(kind: &str) -> Check<Server> {
    Ok(Server {
        kind: kind.to_owned(),
        dir: tempfile::tempdir()?,
        db: None,
        runtime: None,
        refuse: Arc::new(AtomicBool::new(false)),
        half: Arc::new(AtomicBool::new(false)),
        clock: (Instant::now(), 1_000),
        handed: Handed::default(),
    })
}

fn started(row: &J) -> bool {
    matches!(row, J::StepStarted { step, .. } if *step == HANDLER)
}

/// Runs a live server up to its handler and keeps the rows before the handover,
/// with or without the start of the handler.
fn seed(kind: &str, cut: bool) -> Check<Seed> {
    let workflow = workflow(kind)?;
    let mut server = empty(kind)?;
    open(&mut server)?;
    let db = server.db.clone().ok_or("journal")?;
    let runtime = server.runtime.as_mut().ok_or("runtime")?;
    with_test_time(server.clock.0, Some(server.clock.1), || -> Check {
        vb_storage::submit_artifact_with_contracts(
            &db,
            &workflow,
            RuntimePolicy::Strict,
            &[contract()],
        )?;
        runtime.submit_direct_with_inputs_grants_and_contracts(
            RUN,
            workflow.clone(),
            Box::from([]),
            CapabilitySet::empty(),
            Box::from([contract()]),
        )?;
        check_assert_eq!(runtime.tick_all(), Ok(true));
        let ticket = runtime
            .lookup_pending_action_ticket(RUN, 1)
            .ok_or("no ticket")?;
        runtime.fail_action(ticket, ActionFailureCode::Rejected.into())?;
        check_assert_eq!(runtime.tick_all(), Ok(true));
        Ok(())
    })?;
    let mut rows = db.events_for_run_full(RUN)?;
    let at = rows.iter().position(started).ok_or("handler start")?;
    check_condition!(matches!(
        rows.get(at - 1),
        Some(J::ActionFailedEvent { .. })
    ));
    rows.truncate(if cut { at + 1 } else { at });
    Ok(Seed {
        workflow,
        inputs: db.run_inputs(RUN)?.ok_or("run inputs")?,
        rows,
    })
}

fn stopped(kind: &str, seed: &Seed) -> Check<Server> {
    let server = empty(kind)?;
    let db = FjallJournal::open(server.dir.path(), None)?;
    vb_storage::submit_artifact_with_contracts(
        &db,
        &seed.workflow,
        RuntimePolicy::Strict,
        &[contract()],
    )?;
    let (admission, rest) = seed.rows.split_at(ADMISSION_ROWS);
    let durability = vb_storage::DurabilityProfile::Strict;
    db.append_runtime_admission_batch(admission, &seed.inputs, durability)?;
    db.append_strict_batch(rest)?;
    power::lose(server.dir.path(), Arc::new(db))?;
    Ok(server)
}

/// Starts a stopped server on its journal and lets it recover. A run whose batch was
/// refused stands still until somebody resumes it.
fn drive(server: &mut Server, refused: bool) -> Check<&'static str> {
    let recovers = server.runtime.is_none();
    if recovers {
        open(server)?;
    }
    let runtime = server.runtime.as_mut().ok_or("runtime")?;
    if recovers {
        runtime.recover_and_resume(RUN)?;
    } else {
        check_assert_eq!(runtime.tick_all(), Ok(true));
        runtime.resume_run(RUN)?;
    }
    server.refuse.store(refused, Ordering::SeqCst);
    let result = runtime.tick_all();
    server.refuse.store(false, Ordering::SeqCst);
    match result {
        Ok(true) if !refused => Ok("Ok"),
        Err(RuntimeError::JournalFull { .. }) if refused => Ok("Refused"),
        other => Err(format!("unexpected tick {other:?}").into()),
    }
}

fn spend_journal_bytes(server: &mut Server) -> Check {
    let runtime = server.runtime.as_mut().ok_or("runtime")?;
    let state = runtime.shards[0].run_state_get_mut(RUN).ok_or("run")?;
    let budget = state
        .admission
        .as_ref()
        .and_then(|admission| admission.budget());
    state.journal_bytes_written = budget.ok_or("budget")?.max_journal_bytes_total;
    Ok(())
}

fn settle(server: &mut Server) -> Check<&'static str> {
    if server.kind == "Wait" {
        server.clock.0 += Duration::from_millis(11);
        server.clock.1 += 11;
    }
    let runtime = server.runtime.as_mut().ok_or("runtime")?;
    let value = SlotValue::I64(7);
    let encoded_len = encoded_len(&value);
    if let Some(ticket) = runtime.lookup_pending_action_ticket(RUN, u64::from(HANDLER.get())) {
        let output = ActionOutputReady {
            output_slot: SlotIdx::new(2),
            value,
            taint: Taint::Clean,
            encoded_len,
        };
        runtime.complete_action_from_ipc(ticket, output)?;
    } else if let Some(ticket) = runtime.current_pending_ask_ticket(RUN) {
        runtime.answer_ask_from_ipc(AskAnswer {
            ticket,
            answer_slot: ticket.answer_slot(),
            value,
            taint: Taint::Clean,
            encoded_len,
        })?;
    }
    let runtime = server.runtime.as_mut().ok_or("runtime")?;
    let settled = with_test_time(server.clock.0, Some(server.clock.1), || runtime.tick_all());
    if server.half.load(Ordering::SeqCst) {
        check_condition!(matches!(settled, Err(RuntimeError::JournalFull { .. })));
        return Ok("Half");
    }
    check_assert_eq!(settled, Ok(true));
    Ok("Ok")
}

/// What the run waits for, or nothing. Every kind has exactly its own boundary.
fn held(server: &Server) -> Check<bool> {
    let Some(runtime) = &server.runtime else {
        return Ok(false);
    };
    let ticket = runtime.lookup_pending_action_ticket(RUN, u64::from(HANDLER.get()));
    let entry = runtime.capture_timer_entry(RUN).ok();
    let timer = entry.map(|timer| timer.kind);
    if let (Some(entry), Some(db)) = (entry, &server.db) {
        let rows = db.events_for_run_full(RUN)?;
        let row = rows.last().ok_or("no rows")?.seq().get();
        check_assert_eq!(entry.generation, row + 1, "a timer counts from its row");
    }
    let ask = runtime.current_pending_ask_ticket(RUN);
    // Whatever happened to the server, it is still the ticket and the question that
    // somebody outside already works on.
    if let (Some(ticket), Some(db)) = (ticket, &server.db) {
        let rows = db.events_for_run_full(RUN)?;
        let stored = rows.iter().rev().find_map(|row| match row {
            J::ActionScheduledTicket { ticket, .. } => Some(*ticket),
            _ => None,
        });
        check_assert_eq!(Some(ticket), stored);
        check_assert_eq!(ticket, *server.handed.ticket.get_or_init(|| ticket));
    }
    if let Some(ask) = ask {
        check_assert_eq!(ask, *server.handed.ask.get_or_init(|| ask));
    }
    let seen = (ticket.is_some(), timer, ask.is_some());
    let own = match server.kind.as_str() {
        "Action" => (true, None, false),
        "Wait" => (false, Some(PendingTimerKind::Wait), false),
        "Ask" => (false, Some(PendingTimerKind::Ask), true),
        _ => (false, None, true),
    };
    if seen == (false, None, false) {
        return Ok(false);
    }
    if seen == own {
        return Ok(true);
    }
    Err(format!("{}: ticket, timer, question {seen:?}", server.kind).into())
}

fn observe(server: &Server, reply: &str) -> Check<String> {
    let reopened;
    let db = match &server.db {
        Some(db) => db.as_ref(),
        None => {
            reopened = FjallJournal::open(server.dir.path(), None)?;
            &reopened
        }
    };
    power::assert_synced(db)?;
    let rows = db.events_for_run_full(RUN)?;
    let count = |wanted: fn(&J) -> bool| rows.iter().filter(|row| wanted(row)).count();
    let finished = count(|row| matches!(row, J::RunFinished { .. }));
    let failed = count(|row| matches!(row, J::RunFailedEvent { .. }));
    let settled = count(|row| match row {
        J::ActionCompletedEnvelope { ticket, .. } => ticket.step == HANDLER,
        J::WaitResolvedEvent { .. } | J::AskAnsweredEvent { .. } => true,
        _ => false,
    });
    let place = match (server.runtime.is_some(), held(server)?) {
        _ if finished > 0 => "Finished",
        _ if failed > 0 => "Failed",
        (false, _) => "Down",
        (true, true) => "Held",
        (true, false) if settled > 0 => "Done",
        (true, false) => "Open",
    };
    Ok(format!(
        "{reply}|{place}|{}{}{}{}{finished}{failed}",
        count(started),
        count(|row| matches!(row, J::SuspensionDeadlineEvent { step, .. } if *step == HANDLER)),
        count(|row| match row {
            J::ActionScheduledTicket { ticket, .. } => ticket.step == HANDLER,
            J::WaitScheduledEvent { step, .. } | J::AskScheduledEvent { step, .. } => {
                *step == HANDLER
            }
            _ => false,
        }),
        settled,
    ))
}

fn step(server: &mut Server, op: &str) -> Check<String> {
    let (instant, wall) = server.clock;
    let reply = with_test_time(instant, Some(wall), || -> Check<_> {
        match op {
            "drive" | "reopen" | "finish" => drive(server, false),
            "refuse" | "again" => drive(server, true),
            "over" => {
                spend_journal_bytes(server)?;
                drive(server, false)
            }
            "settle" => settle(server),
            "half" => {
                server.half.store(true, Ordering::SeqCst);
                let settled = settle(server);
                server.half.store(false, Ordering::SeqCst);
                settled
            }
            "poke" => {
                let runtime = server.runtime.as_mut().ok_or("runtime")?;
                runtime.resume_run(RUN)?;
                check_assert_eq!(runtime.tick_all(), Ok(true));
                Ok("Ok")
            }
            "crash" => {
                server.runtime = None;
                power::lose(server.dir.path(), server.db.take().ok_or("journal")?)?;
                Ok("-")
            }
            _ => Err("unknown operation".into()),
        }
    })?;
    observe(server, reply)
}

#[test]
fn handler_schedule_replays_every_tlc_path() -> Check {
    let mut seeds = std::collections::BTreeMap::new();
    for kind in ["Action", "Wait", "Ask", "OpenAsk"] {
        for (mark, cut) in [('+', true), ('-', false)] {
            seeds.insert(format!("{kind}{mark}"), seed(kind, cut)?);
        }
    }
    let rows = include_str!("../../tests/fixtures/handler_schedule.txt");
    let walked = replay(
        rows,
        || Ok(None),
        |server: Option<Server>, op| {
            let (mut server, op) = match (server, op.split_once(':')) {
                (Some(server), None) => (server, op),
                (None, Some((case, op))) => {
                    let kind = case.trim_end_matches(['+', '-']);
                    (stopped(kind, seeds.get(case).ok_or("case")?)?, op)
                }
                _ => return Err("path without a case".into()),
            };
            let seen = step(&mut server, op)?;
            Ok((Some(server), seen))
        },
    )?;
    check_assert_eq!(walked, 424);
    Ok(())
}
