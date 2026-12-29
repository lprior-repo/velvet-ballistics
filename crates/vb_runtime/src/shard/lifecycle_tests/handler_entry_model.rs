// `specs/tla/HandlerEntry.tla` row by row: the frame of a run that production drove to the
// failing step, handed to the handler, and the same hand-over read back after a restart.
use std::sync::Arc;
use std::sync::atomic::Ordering;

use vb_core::StepState;
use vb_core::action::ActionContract;
use vb_core::capability::CapabilitySet;
use vb_core::ids::{BranchCount, BranchIdx};
use vb_core::workflow::ErrorRouting;

use super::drive_commit_model::{FULL, Port, RUN, Server, open, restart, step};
use super::*;
use crate::runtime::tlc_paths::Check;
use crate::shard::helpers::timer::with_test_time;
use crate::shard::types::RunState;

const ACTION: ActionId = ActionId::new(0);
const INPUT: SlotIdx = SlotIdx::new(0);
const ERROR: SlotIdx = SlotIdx::new(3);

/// What the step that will fail is. A worker reports the action. The engine fails the
/// other two by itself, because the input is neither a truth value nor a time: a choice
/// in the step loop of the core, and a wait where the runtime dispatches it.
#[derive(Clone, Copy, PartialEq)]
enum Fails {
    Action,
    Choice,
    Wait,
}

fn failing(fails: Fails, next: u16) -> CompiledNodeKind {
    use CompiledNodeKind as K;
    let next = StepIdx::new(next);
    match fails {
        Fails::Action => K::Do {
            action: ACTION,
            input: INPUT,
        },
        Fails::Choice => K::ChooseSlot {
            branches: Box::from([vb_core::workflow::SlotBranch {
                condition: INPUT,
                target: next,
            }]),
            otherwise: vb_core::workflow::BranchContinuation::Target(next),
        },
        Fails::Wait => K::WaitUntil {
            deadline_slot: INPUT,
        },
    }
}

/// The block of the model: two lanes behind step 1, joined at step 6. The handler is an
/// action, so the run stands still at it.
fn plan(
    fails: Fails,
    failed: u16,
    handler: u16,
    named: bool,
    block: bool,
) -> Check<CompiledWorkflow> {
    use CompiledNodeKind as K;
    let (join, lanes) = (StepIdx::new(6), SlotIdx::new(4));
    let set = |index, next| {
        let value = ConstIdx::new(0);
        let kind = if index == handler {
            failing(Fails::Action, next)
        } else {
            K::SetConst { value }
        };
        step(index, kind, Some(1), Some(next))
    };
    let branch = |index: u16| {
        let kind = K::TogetherBranch {
            branch: BranchIdx::new(index / 4),
            entry: StepIdx::new(index + 1),
            join,
            accumulator: lanes,
        };
        step(index, kind, (index == 4).then_some(1), None)
    };
    let work = |index: u16, next| {
        if index != failed {
            return set(index, next);
        }
        let output = (fails == Fails::Action).then_some(2);
        let next = (fails != Fails::Choice).then_some(next);
        let kind = failing(fails, next.unwrap_or(index + 1));
        let mut node = step(index, kind, output, next);
        node.routing.error = ErrorRouting::Handler {
            handler: StepIdx::new(handler),
            error_slot: named.then_some(ERROR),
        };
        node
    };
    let start = K::TogetherStart {
        branches: Box::from([StepIdx::new(2), StepIdx::new(4)]),
        join,
    };
    let joined = K::TogetherJoin {
        branch_count: BranchCount::new(2),
        accumulator: lanes,
    };
    let finish = |index| {
        let result = SlotIdx::new(1);
        step(index, K::Finish { result }, None, None)
    };
    let mut parts = suspended_workflow().ok_or("workflow")?.to_parts();
    let mut nodes = vec![
        work(0, 1),
        step(1, start, Some(4), None),
        branch(2),
        work(3, 4),
        branch(4),
        set(5, 6),
        step(6, joined, Some(1), Some(7)),
        finish(7),
    ];
    if !block {
        for (node, index) in nodes.iter_mut().zip(0..7).skip(1) {
            *node = set(index, index + 1);
        }
    }
    if handler == 8 {
        nodes.extend([set(8, 9), finish(9)]);
    }
    parts.nodes = nodes.into_boxed_slice();
    parts.constants = Box::from([ConstValue::I64(7)]);
    parts.slot_count = 5;
    parts.input_slots = Box::from([vb_core::CompiledInputSlot {
        slot: INPUT,
        kind: vb_core::InputSlotKind::Any,
        constraint: vb_core::CompiledInputConstraint::required(),
    }]);
    Ok(honest_digest_workflow(CompiledWorkflow::try_from_parts(
        parts,
    )?)?)
}

/// `pc|state of the failed step|error slot|lanes|steps charged since the failure`
fn frame(state: &RunState, failed: u16, charged: u64) -> Check<String> {
    let frame = &state.frame;
    let slot = match frame.read_slot(ERROR) {
        Ok(SlotValue::I64(step)) => step.to_string(),
        Ok(other) => return Err(format!("error slot holds {other:?}").into()),
        Err(_) => String::from("-"),
    };
    Ok(format!(
        "{}|{:?}|{slot}|{}|{}",
        frame.pc().get(),
        frame.step_state(StepIdx::new(failed))?,
        frame.parallel_in_flight(),
        frame.executed() - charged
    ))
}

type Runtime = crate::runtime::Runtime;

fn submit(plan: CompiledWorkflow, stop: &str) -> Check<Server> {
    let dir = tempfile::tempdir()?;
    let port = Arc::<Port>::default();
    let (db, runtime) = open(&dir, &port, stop)?;
    let contracts: Box<[ActionContract]> =
        crate::shard::tests::test_fixtures::contracts_through(ACTION)
            .into_vec()
            .into_iter()
            .map(|contract| ActionContract {
                required_capabilities: Box::default(),
                ..contract
            })
            .collect();
    vb_storage::submit_artifact_with_contracts(
        &db,
        &plan,
        vb_core::RuntimePolicy::Strict,
        &contracts,
    )?;
    runtime.submit_direct_with_inputs_grants_and_contracts(
        RUN,
        plan,
        Box::from([(INPUT, SlotValue::Null)]),
        CapabilitySet::empty(),
        contracts,
    )?;
    Ok(Server {
        dir,
        db,
        runtime,
        port,
    })
}

fn state(runtime: &Runtime) -> Check<&RunState> {
    Ok(runtime.inspect_run_state(RUN)?)
}

/// The frame before and behind the hand-over, and the same frame after a restart.
struct Seen {
    entered: String,
    recovered: String,
}

fn seen(server: Server, stop: &str, failed: u16, before: Option<vb_core::RunFrame>) -> Check<Seen> {
    let (lanes, charged) = before.map_or((0, 0), |frame| {
        (frame.parallel_in_flight(), frame.executed())
    });
    let live = state(&server.runtime)?.frame.clone();
    let entered = frame(state(&server.runtime)?, failed, charged)?;
    let server = restart(server, stop)?;
    let recovered = state(&server.runtime)?;
    check_assert_eq!(recovered.frame, live, "the restart moved the run");
    Ok(Seen {
        entered: format!("{lanes}|{entered}"),
        recovered: frame(recovered, failed, charged)?,
    })
}

/// A worker reports the failure. Its row, the start of the handler and the ticket of the
/// handler come in one batch.
fn action_fails(failed: u16, handler: u16, named: bool, block: bool) -> Check<Seen> {
    let plan = plan(Fails::Action, failed, handler, named, block)?;
    let mut server = submit(plan, "action")?;
    check_assert_eq!(server.runtime.tick_all(), Ok(true));
    let shard = server.runtime.shard_for_test(RUN)?;
    let ticket = shard.pending_action_get(RUN).ok_or("no ticket")?;
    let before = state(&server.runtime)?.frame.clone();
    check_assert_eq!(before.step_state(ticket.step)?, StepState::Running);
    check_assert_eq!(ticket.step, StepIdx::new(failed));
    let failure = ActionFailureCode::Rejected;
    server.port.refuse.store(true, Ordering::SeqCst);
    server
        .runtime
        .fail_action_from_ipc(ticket, failure.into())?;
    check_assert_eq!(server.runtime.tick_all(), Err(FULL));
    let shard = server.runtime.shard_for_test(RUN)?;
    check_assert_eq!(shard.pending_action_get(RUN), Some(ticket));
    check_assert_eq!(
        state(&server.runtime)?.frame,
        before,
        "a refusal moved the run"
    );
    server.port.refuse.store(false, Ordering::SeqCst);
    server
        .runtime
        .fail_action_from_ipc(ticket, failure.into())?;
    check_assert_eq!(server.runtime.tick_all(), Ok(true));
    let shard = server.runtime.shard_for_test(RUN)?;
    let next = shard
        .pending_action_get(RUN)
        .ok_or("no ticket of the handler")?;
    check_assert_eq!(next.step, StepIdx::new(handler));
    seen(server, "action", failed, Some(before))
}

/// The engine fails the step while it drives the run one step a tick, and stops at the
/// ticket of the handler.
fn engine_fails(fails: Fails, failed: u16, handler: u16, named: bool) -> Check<Seen> {
    let mut server = submit(plan(fails, failed, handler, named, true)?, "continue")?;
    let mut before = None;
    for _ in 0..8 {
        check_assert_eq!(server.runtime.tick_all(), Ok(true));
        let ticket = server.runtime.shard_for_test(RUN)?.pending_action_get(RUN);
        if let Some(ticket) = ticket {
            check_assert_eq!(ticket.step, StepIdx::new(handler));
            return seen(server, "continue", failed, before);
        }
        let frame = &state(&server.runtime)?.frame;
        if frame.pc() == StepIdx::new(failed) {
            before = Some(frame.clone());
        }
    }
    Err("the run did not come to its handler".into())
}

fn hand_over(fields: &[&str]) -> Check<Seen> {
    let &[cause, failed, handler, named, ..] = fields else {
        return Err("short row".into());
    };
    let (failed, handler, named) = (failed.parse()?, handler.parse()?, named == "slot");
    let same = |one: Seen, other: Seen| -> Check<Seen> {
        check_assert_eq!(one.entered, other.entered);
        check_assert_eq!(one.recovered, other.recovered);
        Ok(one)
    };
    Ok(match cause {
        "action" if failed == 0 => same(
            // The summary of the rows restores a plan without a block, the replay one with it.
            action_fails(failed, handler, named, true)?,
            action_fails(failed, handler, named, false)?,
        )?,
        "action" => action_fails(failed, handler, named, true)?,
        _ => same(
            engine_fails(Fails::Choice, failed, handler, named)?,
            engine_fails(Fails::Wait, failed, handler, named)?,
        )?,
    })
}

fn observe(fields: &[&str]) -> Check<String> {
    let (kind, rest) = fields.split_first().ok_or("empty row")?;
    let seen = hand_over(rest)?;
    let named = rest.get(..4).ok_or("short row")?.join("|");
    Ok(match *kind {
        "enter" => format!("enter|{named}|{}", seen.entered),
        "recover" => format!("recover|{named}|{}", seen.recovered),
        _ => return Err(format!("row {fields:?}").into()),
    })
}

#[test]
fn handler_entry_replays_every_tlc_row() -> Check {
    with_test_time(std::time::Instant::now(), Some(1_000), || -> Check {
        let mut wrong = Vec::new();
        let mut rows = 0;
        for row in include_str!("../../../tests/fixtures/handler_entry.txt").lines() {
            rows += 1;
            match observe(&row.split('|').collect::<Vec<_>>()) {
                Ok(seen) if seen == row => {}
                other => wrong.push(format!("model {row}: engine {other:?}")),
            }
        }
        check_assert_eq!(rows, 24);
        check_condition!(wrong.is_empty(), "{}", wrong.join("\n"));
        Ok(())
    })
}
