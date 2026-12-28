// `specs/tla/HandlerEntry.tla` row by row: the frame of a run that production drove to the
// failing step, handed to the handler, and the same hand-over read back after a restart.
use std::sync::Arc;
use std::sync::atomic::Ordering;

use vb_core::StepState;
use vb_core::action::ActionContract;
use vb_core::capability::CapabilitySet;
use vb_core::engine::{EngineError, ErrorHandlerOutcome, route_error_handler};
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

/// The block of the model: two lanes behind step 1, joined at step 6. The step that will
/// fail is the action.
fn plan(failed: u16, handler: u16, named: bool, block: bool) -> Check<CompiledWorkflow> {
    use CompiledNodeKind as K;
    let (join, lanes) = (StepIdx::new(6), SlotIdx::new(4));
    let set = |index, next| {
        let value = ConstIdx::new(0);
        step(index, K::SetConst { value }, Some(1), Some(next))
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
        let kind = K::Do {
            action: ACTION,
            input: INPUT,
        };
        let mut node = step(index, kind, Some(2), Some(next));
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

fn enter(cause: &str, failed: u16, handler: u16, named: bool) -> Check<String> {
    let mut shard = Shard::new(small_config())?;
    submit_run(
        &mut shard,
        RUN,
        plan(failed, handler, named, true)?,
        &[(INPUT, SlotValue::I64(1))],
    );
    let ticket = shard.pending_action_get(RUN).ok_or("no ticket")?;
    assert_eq!(ticket.step, StepIdx::new(failed));
    let mut state = shard.run_state_get(RUN).cloned().ok_or("no run")?;
    let (lanes, charged) = (state.frame.parallel_in_flight(), state.frame.executed());
    assert_eq!(state.frame.step_state(ticket.step)?, StepState::Running);
    if cause == "action" {
        let failure = ActionFailureCode::Rejected.into();
        let preflight =
            crate::shard::lifecycle::preflight_action_failure(&state, ticket, &failure)?;
        crate::shard::lifecycle::apply_action_failure_preflight(&mut state, &preflight)?;
    } else {
        // What the engine does with a step that failed by itself, in this order.
        state.frame.mark_failed(ticket.step)?;
        let error = EngineError::InternalInvariantViolation {
            reason: "test".into(),
        };
        let outcome = route_error_handler(&state.workflow, &mut state.frame, ticket.step, &error)?;
        assert_eq!(outcome, ErrorHandlerOutcome::Routed);
    }
    Ok(format!("{lanes}|{}", frame(&state, failed, charged)?))
}

/// The server dies behind the row of the failed action, before a step of the handler is written.
fn recover(named: bool, block: bool) -> Check<String> {
    let dir = tempfile::tempdir()?;
    let port = Arc::<Port>::default();
    let (db, mut runtime) = open(&dir, &port, "action")?;
    let plan = plan(0, 8, named, block)?;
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
        Box::from([(INPUT, SlotValue::I64(1))]),
        CapabilitySet::empty(),
        contracts,
    )?;
    assert_eq!(runtime.tick_all(), Ok(true));
    let shard = runtime.shard_for_test(RUN)?;
    let ticket = shard.pending_action_get(RUN).ok_or("no ticket")?;
    let state = shard.run_state_get(RUN).ok_or("no run")?;
    let charged = state.frame.executed();
    port.refuse.store(true, Ordering::SeqCst);
    runtime.fail_action_from_ipc(ticket, ActionFailureCode::Rejected.into())?;
    assert_eq!(runtime.tick_all(), Err(FULL));
    let state = |runtime: &crate::runtime::Runtime| {
        runtime
            .inspect_run_state(RUN)
            .map(|state| state.frame.clone())
    };
    let live = state(&runtime)?;
    let server = restart(
        Server {
            dir,
            db,
            runtime,
            port,
        },
        "action",
    )?;
    let recovered = state(&server.runtime)?;
    assert_eq!(recovered, live, "the restart moved the run");
    let seen = frame(server.runtime.inspect_run_state(RUN)?, 0, charged)?;
    Ok(seen)
}

fn observe(fields: &[&str]) -> Check<String> {
    Ok(match *fields {
        ["enter", cause, failed, handler, named, ..] => {
            let seen = enter(cause, failed.parse()?, handler.parse()?, named == "slot")?;
            format!("enter|{cause}|{failed}|{handler}|{named}|{seen}")
        }
        ["recover", named, ..] => {
            // The summary of the rows restores a plan without a block, the replay one with it.
            let seen = recover(named == "slot", false)?;
            assert_eq!(recover(named == "slot", true)?, seen);
            format!("recover|{named}|{seen}")
        }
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
        assert_eq!(rows, 14);
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        Ok(())
    })
}
