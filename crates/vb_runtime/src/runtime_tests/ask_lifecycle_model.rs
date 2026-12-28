use crate::journal::StorageRuntimeJournal;
use crate::runtime::tlc_paths::{Check, replay};
use crate::shard::AskTicket;
use vb_storage::{FjallJournal, JournalEvent};

const RUN: RunId = RunId::new(96_001);
const TIMEOUT: Duration = Duration::from_millis(10);

/// One server on a journal directory that outlives it.
struct Server {
    dir: tempfile::TempDir,
    db: Arc<FjallJournal>,
    runtime: Runtime,
    ticket: AskTicket,
    clock: (Instant, u64),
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

fn asking_server() -> Check<Server> {
    let mut parts = ask_waiting_workflow().ok_or("workflow")?.to_parts();
    parts.constants = Box::from([ConstValue::I64(0), ConstValue::I64(10)]);
    parts.digest = WorkflowDigest::from_bytes([0; 32]);
    parts.digest = WorkflowDigest::from_bytes(blake3::hash(&postcard::to_allocvec(&parts)?).into());
    let workflow = vb_core::CompiledWorkflow::try_from_parts(parts)?;
    let dir = tempfile::tempdir()?;
    let (db, mut runtime) = open(&dir)?;
    let clock = (Instant::now(), 1_000);
    let ticket = with_test_time(clock.0, Some(clock.1), || -> Check<_> {
        vb_storage::submit_artifact_with_contracts(&db, &workflow, RuntimePolicy::Strict, &[])?;
        runtime.submit_direct(RUN, workflow)?;
        assert_eq!(runtime.tick_all(), Ok(true));
        Ok(runtime.current_pending_ask_ticket(RUN).ok_or("no ask")?)
    })?;
    Ok(Server {
        dir,
        db,
        runtime,
        ticket,
        clock,
    })
}

fn restart(server: Server) -> Check<(Server, &'static str)> {
    let Server {
        dir,
        db,
        runtime,
        ticket,
        clock,
    } = server;
    drop(runtime);
    drop(db);
    let (db, mut runtime) = open(&dir)?;
    let reply = match runtime.recover_and_resume(RUN) {
        Ok(()) => {
            assert_eq!(runtime.tick_all(), Ok(true));
            "Recovered"
        }
        Err(RuntimeError::RecoveryCannotResume { reason }) if reason == "terminal_state" => "Over",
        Err(error) => return Err(error.into()),
    };
    let server = Server {
        dir,
        db,
        runtime,
        ticket,
        clock,
    };
    Ok((server, reply))
}

fn answer(server: &Server, told: bool) -> Check<&'static str> {
    let value = SlotValue::I64(42);
    let answer = AskAnswer {
        ticket: server.ticket,
        answer_slot: server.ticket.answer_slot(),
        value,
        taint: Taint::Clean,
        encoded_len: encoded_len(&value),
    };
    let reply = if told {
        server.runtime.answer_ask(answer)
    } else {
        server.runtime.answer_ask_from_ipc(answer)
    };
    match reply {
        Ok(()) => Ok("Accepted"),
        Err(RuntimeError::InvalidActionCompletion | RuntimeError::RunNotFound) => Ok("Refused"),
        Err(error) => Err(error.into()),
    }
}

fn observe(server: &Server, reply: &str) -> Check<String> {
    let ask = match server.runtime.current_pending_ask_ticket(RUN) {
        Some(ticket) if ticket == server.ticket => "open",
        Some(_) => "reissued",
        None => "closed",
    };
    let rows = server.db.events_for_run_full(RUN)?;
    let count = |wanted: fn(&JournalEvent) -> bool| rows.iter().filter(|row| wanted(row)).count();
    Ok(format!(
        "{reply}|{ask}|{}{}{}{}",
        count(|row| matches!(row, JournalEvent::AskAnsweredEvent { .. })),
        count(|row| matches!(row, JournalEvent::AskTimedOutEvent { .. })),
        count(|row| matches!(row, JournalEvent::RunFinished { .. })),
        count(|row| matches!(row, JournalEvent::RunFailedEvent { .. })),
    ))
}

fn step(mut server: Server, op: &str) -> Check<(Server, String)> {
    if op == "expire" {
        server.clock.0 += TIMEOUT;
        server.clock.1 += 10;
    }
    let (instant, wall) = server.clock;
    with_test_time(instant, Some(wall), || {
        let reply = match op {
            "answer" | "told" => answer(&server, op == "told")?,
            "expire" => "-",
            "tick" => {
                let result = server.runtime.tick_all();
                if let Err(RuntimeError::InvalidActionCompletion | RuntimeError::RunNotFound) = result {
                    "Closed"
                } else {
                    assert_eq!(result, Ok(true));
                    "Ok"
                }
            }
            "crash" => {
                let (restarted, reply) = restart(server)?;
                server = restarted;
                reply
            }
            _ => return Err("unknown operation".into()),
        };
        let seen = observe(&server, reply)?;
        Ok((server, seen))
    })
}

#[test]
fn ask_lifecycle_replays_every_tlc_path() -> Check {
    let rows = include_str!("../../tests/fixtures/ask_lifecycle.txt");
    assert_eq!(replay(rows, asking_server, step)?, 360);
    Ok(())
}
