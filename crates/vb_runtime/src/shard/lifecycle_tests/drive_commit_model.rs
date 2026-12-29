// `specs/tla/DriveCommit.tla` row by row: one drive of a real run in a strict runtime on
// Fjall, the restart behind it, and the strict reader on the finished history.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use vb_core::StepState;
use vb_core::action::{ActionContract, ActionTicket};
use vb_core::capability::CapabilitySet;
use vb_core::workflow::CompiledNode;
use vb_storage::recovery::complete_scalar::replay_complete_scalar;
use vb_storage::{EventSeq, FjallJournal, JournalEvent};

use super::terminal_commit_model::live;
use super::*;
use crate::journal::RuntimeJournal;
use crate::recovery::RuntimeRecoveryProduct;
use crate::runtime::tlc_paths::Check;
use crate::runtime::{Runtime, batch_port, power};
use crate::shard::helpers::timer::with_test_time;

pub(super) const RUN: RunId = RunId::new(80_100);
const ACTION: ActionId = ActionId::new(0);
pub(super) const FULL: RuntimeError = RuntimeError::JournalFull { capacity: 0 };

/// The journal of the run under test: what was offered to it, and whether it refuses a drive.
#[derive(Default)]
pub(super) struct Port {
    pub(super) refuse: AtomicBool,
    offered: Mutex<Vec<String>>,
}

pub(super) struct Server {
    pub(super) dir: tempfile::TempDir,
    pub(super) db: Arc<FjallJournal>,
    pub(super) runtime: Runtime,
    pub(super) port: Arc<Port>,
}

fn squeeze(codes: impl Iterator<Item = char>) -> String {
    let mut out = String::new();
    for code in codes {
        if code != 'E' || !out.ends_with('E') {
            out.push(code);
        }
    }
    out
}

fn offered_codes(events: &[RuntimeJournalEvent]) -> String {
    use RuntimeJournalEvent as E;
    squeeze(events.iter().map(|event| match event {
        E::StepStarted { .. } | E::SlotWritten { .. } | E::StepSucceeded { .. } => 'E',
        E::SuspensionDeadline { .. } => 'L',
        E::WaitScheduled { .. } => 'W',
        E::AskScheduled { .. } => 'Q',
        E::ActionScheduledTicket { .. } => 'A',
        E::RunFinished { .. } => 'R',
        E::RunFailed { .. } => 'F',
        E::RetryCheckpoint { .. } => 'K',
        _ => '?',
    }))
}

/// The rows behind the admission.
fn stored_codes(rows: &[JournalEvent]) -> String {
    use JournalEvent as E;
    squeeze(rows.iter().filter_map(|row| match row {
        E::RunAccepted { .. }
        | E::RunAdmission { .. }
        | E::RunAdmissionBudget { .. }
        | E::RunBudgetOriginEvent { .. }
        | E::CompatibilityDecisionEvent { .. }
        | E::TenantAdmissionEvent { .. } => None,
        E::StepStarted { .. } | E::SlotWrittenEvent { .. } | E::StepSucceeded { .. } => Some('E'),
        E::SuspensionDeadlineEvent { .. } => Some('L'),
        E::WaitScheduledEvent { .. } => Some('W'),
        E::AskScheduledEvent { .. } => Some('Q'),
        E::ActionScheduledTicket { .. } => Some('A'),
        E::RunFinished { .. } => Some('R'),
        E::RunFailedEvent { .. } => Some('F'),
        E::RetryCheckpoint { .. } => Some('K'),
        _ => Some('?'),
    }))
}

pub(super) fn step(
    index: u16,
    kind: CompiledNodeKind,
    output: Option<u16>,
    next: Option<u16>,
) -> CompiledNode {
    vb_core::workflow::node(
        StepIdx::new(index),
        kind,
        output.map(SlotIdx::new),
        next.map(StepIdx::new),
    )
}

/// Finishes without its action, or stops at it. The action makes the strict reader
/// replay every row.
fn branching_plan(finishes: bool) -> Check<CompiledWorkflow> {
    let mut parts = timer_wait_workflow().ok_or("workflow")?.to_parts();
    let condition = vb_core::workflow::SlotBranch {
        condition: SlotIdx::ZERO,
        target: StepIdx::new(3),
    };
    parts.nodes = Box::from([
        step(
            0,
            CompiledNodeKind::SetConst {
                value: ConstIdx::new(0),
            },
            Some(0),
            Some(1),
        ),
        step(
            1,
            CompiledNodeKind::ChooseSlot {
                branches: Box::from([condition]),
                otherwise: vb_core::workflow::BranchContinuation::Target(StepIdx::new(2)),
            },
            None,
            None,
        ),
        step(
            2,
            CompiledNodeKind::Do {
                action: ACTION,
                input: SlotIdx::ZERO,
            },
            Some(1),
            Some(3),
        ),
        step(
            3,
            CompiledNodeKind::Finish {
                result: SlotIdx::ZERO,
            },
            None,
            None,
        ),
    ]);
    parts.constants = Box::from([ConstValue::Bool(finishes)]);
    parts.slot_count = 2;
    Ok(CompiledWorkflow::try_from_parts(parts)?)
}

pub(super) fn plan(stop: &str) -> Check<CompiledWorkflow> {
    let plan = match stop {
        "wait" | "continue" | "spent" => timer_wait_workflow().ok_or("workflow")?,
        "ask" | "openask" => {
            let mut parts = timer_ask_workflow().ok_or("workflow")?.to_parts();
            // The fixture asks with a text that only a compiled source would bring along.
            for text in &mut parts.constants {
                if matches!(text, ConstValue::Symbol(_)) {
                    *text = ConstValue::I64(5);
                }
            }
            for node in &mut parts.nodes {
                if stop == "openask"
                    && let CompiledNodeKind::Ask { timeout_slot, .. } = &mut node.kind
                {
                    *timeout_slot = None.into();
                }
            }
            CompiledWorkflow::try_from_parts(parts)?
        }
        "finish" | "action" => branching_plan(stop == "finish")?,
        other => return Err(format!("unknown stop {other}").into()),
    };
    Ok(honest_digest_workflow(plan)?)
}

pub(super) fn contracts(plan: &CompiledWorkflow) -> Box<[ActionContract]> {
    let acts = plan
        .to_parts()
        .nodes
        .iter()
        .any(|node| matches!(node.kind, CompiledNodeKind::Do { .. }));
    let known = crate::shard::tests::test_fixtures::contracts_through(ACTION);
    known
        .into_vec()
        .into_iter()
        .filter(|_| acts)
        .map(|contract| ActionContract {
            required_capabilities: Box::default(),
            ..contract
        })
        .collect()
}

pub(super) fn open(
    dir: &tempfile::TempDir,
    port: &Arc<Port>,
    stop: &str,
) -> Check<(Arc<FjallJournal>, Runtime)> {
    let db = Arc::new(FjallJournal::open(dir.path(), None)?);
    let port = port.clone();
    let journal = batch_port::intercept(&db, move |inner, events, seq| {
        let codes = offered_codes(events);
        let drives = codes.contains(['E', 'R', 'F']);
        if drives {
            port.offered
                .lock()
                .map_err(|_| RuntimeError::JournalPoisoned)?
                .push(codes);
        }
        if drives && port.refuse.load(Ordering::SeqCst) {
            return Err(FULL);
        }
        inner.append_sequenced_batch(events, seq)
    });
    let config = ShardConfig {
        policy: vb_core::RuntimePolicy::Strict,
        step_budget_per_tick: if stop == "continue" { 1 } else { 100 },
        ..ShardConfig::default()
    };
    Ok((
        db,
        Runtime::new(std::num::NonZeroUsize::MIN, config, journal)?,
    ))
}

/// A run whose admission is on disk and whose first drive the journal has refused.
fn admitted(stop: &str) -> Check<Server> {
    let (dir, port) = (tempfile::tempdir()?, Arc::<Port>::default());
    let (db, mut runtime) = open(&dir, &port, stop)?;
    let plan = plan(stop)?;
    let contracts = contracts(&plan);
    vb_storage::submit_artifact_with_contracts(
        &db,
        &plan,
        vb_core::RuntimePolicy::Strict,
        &contracts,
    )?;
    runtime.submit_direct_with_inputs_grants_and_contracts(
        RUN,
        plan,
        Box::default(),
        CapabilitySet::empty(),
        contracts,
    )?;
    port.refuse.store(true, Ordering::SeqCst);
    check_assert_eq!(runtime.tick_all(), Err(FULL));
    port.refuse.store(false, Ordering::SeqCst);
    port.offered.lock().map_err(|_| "offered")?.clear();
    check_assert_eq!(stored_codes(&db.events_for_run_full(RUN)?), "");
    Ok(Server {
        dir,
        db,
        runtime,
        port,
    })
}

/// Leaves the run no byte behind its admission, or no transition at all.
fn limit(server: &mut Server, stop: &str, budget: &str) -> Check {
    let state = server
        .runtime
        .shard_for_test(RUN)?
        .run_state_get_mut(RUN)
        .ok_or("no run")?;
    let admission = state.admission.take().ok_or("no admission")?;
    let mut limits = admission.budget().ok_or("no budget")?;
    if budget == "over" {
        limits.max_journal_bytes_total = state.journal_bytes_written;
    }
    if stop == "spent" {
        limits.max_transitions = 0;
    }
    state.admission = Some(admission.with_attached_budget(limits));
    Ok(())
}

/// The ticket that is out is the one in the journal.
fn assert_ticket(server: &Server) -> Check<Option<ActionTicket>> {
    let rows = server.db.events_for_run_full(RUN)?;
    let stored = rows.iter().find_map(|row| match row {
        JournalEvent::ActionScheduledTicket { ticket, .. } => Some(*ticket),
        _ => None,
    });
    check_assert_eq!(server.runtime.lookup_pending_action_ticket(RUN, 2), stored);
    Ok(stored)
}

/// `place|timer, question, ticket and quota` as the model prints them.
fn held(runtime: &mut Runtime) -> Check<String> {
    let ask = runtime.current_pending_ask_ticket(RUN).is_some();
    let ticket = runtime.lookup_pending_action_ticket(RUN, 2);
    let shard = runtime.shard_for_test(RUN)?;
    let timer = shard.pending_timer_get(RUN).is_some();
    let quota = shard.charged_quotas.contains_key(&RUN);
    check_assert_eq!(shard.ledger.reservations.contains_key(&RUN), quota);
    check_condition!(!shard.checked_out_run_contains(RUN));
    let present = shard.run_state_contains(RUN);
    check_assert_eq!(shard.runtime_state_get(RUN).is_some(), present);
    let place = match shard.run_state_get(RUN) {
        None => "gone",
        Some(state) => match state.frame.step_state(state.frame.pc())? {
            StepState::Waiting | StepState::Asking => "parked",
            StepState::Running if ticket.is_some() => "parked",
            _ => "ready",
        },
    };
    let flag = |held: bool, code| if held { code } else { '-' };
    Ok(format!(
        "{place}|{}{}{}{}",
        flag(timer, 'T'),
        flag(ask, 'Q'),
        flag(ticket.is_some(), 'A'),
        flag(quota, '$')
    ))
}

/// Drives once. Returns `result|offered|stored|place|held`.
fn drive(server: &mut Server, refuse: bool) -> Check<String> {
    let before = live(server.runtime.shard_for_test(RUN)?, RUN);
    let prior = server.db.events_for_run_full(RUN)?;
    server.port.refuse.store(refuse, Ordering::SeqCst);
    let shard = server.runtime.shard_for_test(RUN)?;
    let (finished, failed) = (shard.counters().snapshot(), shard.usage_snapshot());
    let result = shard.drive_run(RUN);
    let after = live(shard, RUN);
    power::assert_synced(&server.db)?;
    let rows = server.db.events_for_run_full(RUN)?;
    let reply = match result {
        Ok(()) => "Ok",
        Err(error) if refuse && error == FULL => {
            check_assert_eq!(after, before, "a refusal changes nothing");
            check_assert_eq!(shard.usage_snapshot(), failed);
            check_assert_eq!(rows, prior);
            "Refused"
        }
        Err(error) => return Err(error.into()),
    };
    let stored = stored_codes(&rows);
    let ended = |code| u64::from(stored.contains(code));
    let counters = shard.counters().snapshot();
    check_assert_eq!(
        counters.runs_completed,
        finished.runs_completed + ended('R')
    );
    check_assert_eq!(counters.runs_failed, finished.runs_failed + ended('F'));
    check_assert_eq!(
        shard.terminal_runs_contains(RUN),
        ended('R') + ended('F') > 0
    );
    let offered = std::mem::take(&mut *server.port.offered.lock().map_err(|_| "offered")?);
    let [offered] = offered.as_slice() else {
        return Err(format!("one batch, got {offered:?}").into());
    };
    Ok(format!(
        "{reply}|{offered}|{stored}|{}",
        held(&mut server.runtime)?
    ))
}

/// Restarts on what is on disk and lets the shard serve the recovery, but not the next drive.
pub(super) fn restart(server: Server, stop: &str) -> Check<Server> {
    let Server {
        dir,
        db,
        runtime,
        port,
    } = server;
    drop(runtime);
    power::lose(dir.path(), db)?;
    let (db, mut runtime) = open(&dir, &port, stop)?;
    port.refuse.store(true, Ordering::SeqCst);
    match runtime.recover_product(RUN)? {
        RuntimeRecoveryProduct::Resumable(_) => {
            runtime.recover_and_resume(RUN)?;
            match runtime.tick_all() {
                Ok(true) => {}
                Err(error) if error == FULL => {}
                other => return Err(format!("recovery tick {other:?}").into()),
            }
        }
        RuntimeRecoveryProduct::CannotResume(_) => {
            check_condition!(matches!(
                runtime.recover_and_resume(RUN),
                Err(RuntimeError::RecoveryCannotResume { reason }) if reason == "terminal_state"
            ));
        }
        other => return Err(format!("recovery product {other:?}").into()),
    }
    Ok(Server {
        dir,
        db,
        runtime,
        port,
    })
}

fn recover(stop: &str, budget: &str, rows: &str) -> Check<String> {
    let mut server = admitted(stop)?;
    if !rows.is_empty() {
        limit(&mut server, stop, budget)?;
        drive(&mut server, false)?;
    }
    let handed = assert_ticket(&server)?;
    let mut server = restart(server, stop)?;
    check_assert_eq!(assert_ticket(&server)?, handed);
    let stored = stored_codes(&server.db.events_for_run_full(RUN)?);
    Ok(format!("{stored}|{}", held(&mut server.runtime)?))
}

/// The finished history as the engine wrote it, with one kind of damage.
fn damaged(mut rows: Vec<JournalEvent>, damage: &str) -> Check<Vec<JournalEvent>> {
    let end = rows.pop().ok_or("no rows")?;
    let JournalEvent::RunFinished {
        run,
        seq,
        result,
        attempt,
    } = end
    else {
        return Err(format!("the history ends in {end:?}").into());
    };
    let at = |seq, result| JournalEvent::RunFinished {
        run,
        seq,
        result,
        attempt,
    };
    let next = EventSeq::new(seq.get() + 1);
    match damage {
        "whole" => rows.push(at(seq, result)),
        "cut" => {}
        "twice" => rows.extend([at(seq, result), at(next, result)]),
        "slot" => rows.push(at(seq, SlotIdx::new(result.get() + 1))),
        "early" => {
            let mut last = rows.pop().ok_or("no evidence")?;
            let JournalEvent::StepSucceeded { seq: before, .. } = &mut last else {
                return Err(format!("the evidence ends in {last:?}").into());
            };
            rows.push(at(*before, result));
            *before = seq;
            rows.push(last);
        }
        other => return Err(format!("unknown damage {other}").into()),
    }
    Ok(rows)
}

fn read(damage: &str) -> Check<&'static str> {
    let mut server = admitted("finish")?;
    drive(&mut server, false)?;
    let plan = plan("finish")?;
    let rows = damaged(server.db.events_for_run_full(RUN)?, damage)?;
    Ok(match replay_complete_scalar(&rows, &plan) {
        Ok(Some(replay)) => {
            let frame = replay.into_frame();
            check_assert_eq!((frame.pc(), frame.executed()), (StepIdx::new(3), 3));
            "Read"
        }
        Ok(None) => return Err("the reader did not replay the history".into()),
        Err(_) => "Damaged",
    })
}

fn observe(fields: &[&str]) -> Check<String> {
    Ok(match *fields {
        ["drive", stop, budget, result, ..] => {
            let mut server = admitted(stop)?;
            limit(&mut server, stop, budget)?;
            let seen = drive(&mut server, result == "Refused")?;
            format!("drive|{stop}|{budget}|{seen}")
        }
        ["recover", stop, budget, rows, ..] => {
            format!("recover|{stop}|{budget}|{}", recover(stop, budget, rows)?)
        }
        ["read", damage, _] => format!("read|{damage}|{}", read(damage)?),
        _ => return Err(format!("row {fields:?}").into()),
    })
}

#[test]
fn drive_commit_replays_every_tlc_row() -> Check {
    let clock = (std::time::Instant::now(), 1_000);
    with_test_time(clock.0, Some(clock.1), || -> Check {
        let mut wrong = Vec::new();
        let mut rows = 0;
        for row in include_str!("../../../tests/fixtures/drive_commit.txt").lines() {
            rows += 1;
            match observe(&row.split('|').collect::<Vec<_>>()) {
                Ok(seen) if seen == row => {}
                other => wrong.push(format!("model {row}: engine {other:?}")),
            }
        }
        check_assert_eq!(rows, 61);
        check_condition!(wrong.is_empty(), "{}", wrong.join("\n"));
        Ok(())
    })
}

include!("byte_failure_order.rs");
