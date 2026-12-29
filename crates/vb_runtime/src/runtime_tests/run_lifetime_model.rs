use crate::runtime::batch_port;
use crate::runtime::tlc_paths::{Check, replay};
use std::sync::atomic::{AtomicBool, Ordering};
use vb_core::workflow::CompiledWorkflow;
use vb_storage::{FjallJournal, JournalEvent};

const RUN: RunId = RunId::new(96_101);
const ACTION: ActionId = ActionId::new(0);
const STARTED: u64 = 1_000;

struct Server {
    dir: tempfile::TempDir,
    db: Arc<FjallJournal>,
    runtime: Runtime,
    refuse: Arc<AtomicBool>,
    tight: bool,
    instant: Instant,
    wall: u64,
}

/// Waits for years, then calls an action, so the run holds quota all the time.
fn long_wait() -> Check<CompiledWorkflow> {
    let node = vb_core::workflow::node;
    let mut parts = wait_then_finish_workflow().ok_or("workflow")?.to_parts();
    parts.nodes = Box::from([
        node(
            StepIdx::ZERO,
            CompiledNodeKind::SetConst {
                value: ConstIdx::new(0),
            },
            Some(SlotIdx::ZERO),
            Some(StepIdx::new(1)),
        ),
        node(
            StepIdx::new(1),
            CompiledNodeKind::WaitUntil {
                deadline_slot: SlotIdx::ZERO,
            },
            None,
            Some(StepIdx::new(2)),
        ),
        node(
            StepIdx::new(2),
            CompiledNodeKind::Do {
                action: ACTION,
                input: SlotIdx::ZERO,
            },
            Some(SlotIdx::ZERO),
            Some(StepIdx::new(3)),
        ),
        node(
            StepIdx::new(3),
            CompiledNodeKind::Finish {
                result: SlotIdx::ZERO,
            },
            None,
            None,
        ),
    ]);
    parts.constants = Box::from([ConstValue::I64(100_000_000_000)]);
    parts.slot_count = 1;
    parts.digest = WorkflowDigest::from_bytes([0; 32]);
    parts.digest = WorkflowDigest::from_bytes(blake3::hash(&postcard::to_allocvec(&parts)?).into());
    Ok(CompiledWorkflow::try_from_parts(parts)?)
}

fn open(dir: &tempfile::TempDir, refuse: &Arc<AtomicBool>) -> Check<(Arc<FjallJournal>, Runtime)> {
    let db = Arc::new(FjallJournal::open(dir.path(), None)?);
    let refuse = refuse.clone();
    let journal = batch_port::intercept(&db, move |inner, events, seq| {
        let fails = events
            .iter()
            .any(|event| matches!(event, RuntimeJournalEvent::RunFailed { .. }));
        if fails && refuse.load(Ordering::SeqCst) {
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

fn admitted() -> Check<Server> {
    let workflow = long_wait()?;
    let dir = tempfile::tempdir()?;
    let refuse = Arc::new(AtomicBool::new(false));
    let (db, mut runtime) = open(&dir, &refuse)?;
    let instant = Instant::now();
    let contract = ActionContract {
        required_capabilities: Box::default(),
        ..action_contract(ACTION, 1, 1)
    };
    with_test_time(instant, Some(STARTED), || -> Check {
        vb_storage::submit_artifact_with_contracts(
            &db,
            &workflow,
            RuntimePolicy::Strict,
            std::slice::from_ref(&contract),
        )?;
        runtime.submit_direct_with_grants_and_contracts(
            RUN,
            workflow,
            CapabilitySet::empty(),
            Box::from([contract.clone()]),
        )?;
        check_assert_eq!(runtime.tick_all(), Ok(true));
        check_condition!(runtime.shards[0].pending_timer_contains(RUN));
        Ok(())
    })?;
    Ok(Server {
        dir,
        db,
        runtime,
        refuse,
        tight: false,
        instant,
        wall: STARTED,
    })
}

/// Leaves the run no journal bytes for another row.
fn spend_journal_budget(runtime: &mut Runtime) -> Check {
    let state = runtime.shards[0].run_state_get_mut(RUN).ok_or("no run")?;
    let written = state.journal_bytes_written;
    let admission = state.admission.take().ok_or("no admission")?;
    let mut budget = admission.budget().ok_or("no budget")?;
    budget.max_journal_bytes_total = written;
    state.admission = Some(admission.with_attached_budget(budget));
    Ok(())
}

fn wait(server: &mut Server) -> Check {
    let seconds = vb_core::BoundednessPolicy::DEFAULT.absolute_max_run_time_seconds;
    server.wall = if server.wall == STARTED {
        STARTED + seconds * 1_000
    } else {
        server.wall + 1
    };
    Ok(())
}

fn restart(server: Server) -> Check<(Server, &'static str)> {
    let Server {
        dir,
        db,
        runtime,
        refuse,
        tight,
        instant,
        wall,
    } = server;
    drop(runtime);
    crate::runtime::power::lose(dir.path(), db)?;
    let (db, mut runtime) = open(&dir, &refuse)?;
    let failed = db
        .events_for_run_full(RUN)?
        .iter()
        .any(|row| matches!(row, JournalEvent::RunFailedEvent { .. }));
    let reply = match runtime.recover_and_resume(RUN) {
        Ok(()) => {
            check_assert_eq!(runtime.tick_all(), Ok(true));
            if tight {
                spend_journal_budget(&mut runtime)?;
            }
            "Recovered"
        }
        Err(RuntimeError::RecoveryCannotResume { .. }) if failed => "Over",
        Err(RuntimeError::RecoveryCannotResume { reason }) if reason == "run_lifetime_expired" => {
            "Expired"
        }
        Err(error) => return Err(error.into()),
    };
    let server = Server {
        dir,
        db,
        runtime,
        refuse,
        tight,
        instant,
        wall,
    };
    Ok((server, reply))
}

fn observe(server: &Server, reply: &str) -> Check<String> {
    let shard = &server.runtime.shards[0];
    let place = match (
        shard.run_state_contains(RUN),
        shard.terminal_runs_contains(RUN),
    ) {
        (true, false) => "Live",
        (false, true) => "Terminal",
        (false, false) => "Absent",
        (true, true) => return Err("live and terminal".into()),
    };
    if shard.checked_out_run_contains(RUN) {
        return Err("still checked out between ticks".into());
    }
    let charged = shard.charged_quotas.contains_key(&RUN);
    check_assert_eq!(charged, server.runtime.global_cost_usage() > 0);
    let failed = server
        .db
        .events_for_run_full(RUN)?
        .iter()
        .filter(|row| matches!(row, JournalEvent::RunFailedEvent { .. }))
        .count();
    Ok(format!("{reply}|{place}|{}|{failed}", u8::from(charged)))
}

fn step(mut server: Server, op: &str) -> Check<(Server, String)> {
    if op == "wait" {
        wait(&mut server)?;
    }
    with_test_time(server.instant, Some(server.wall), || {
        let reply = match op {
            "wide" | "wait" => "-",
            "tight" => {
                server.tight = true;
                spend_journal_budget(&mut server.runtime)?;
                "-"
            }
            "tick" => {
                check_assert_eq!(server.runtime.tick_all(), Ok(true));
                "Ok"
            }
            "refuse" => {
                server.refuse.store(true, Ordering::SeqCst);
                let refused = server.runtime.tick_all();
                server.refuse.store(false, Ordering::SeqCst);
                check_condition!(refused.is_err());
                "Refused"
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
fn run_lifetime_replays_every_tlc_path() -> Check {
    let rows = include_str!("../../tests/fixtures/run_lifetime.txt");
    check_assert_eq!(replay(rows, admitted, step)?, 96);
    Ok(())
}
