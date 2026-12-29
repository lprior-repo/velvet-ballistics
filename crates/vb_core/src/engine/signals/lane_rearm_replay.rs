use super::{ChainStep, LaneRearm, chain_step, lane_rearm};
use crate::frame::{RunFrame, StepState};
use crate::ids::{ConstIdx, RunId, SlotIdx, StepIdx, WorkflowDigest};
use crate::value::ConstValue;
use crate::workflow::{
    CompiledInputConstraint, CompiledInputSlot, CompiledNode, CompiledNodeKind, CompiledWorkflow,
    ErrorRouting, InputSlotKind, ResourceContract, WorkflowParts, node, try_from_parts_detected,
};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const LANE_END: u16 = 4;

fn ensure_equal<T>(actual: T, expected: T, row: &str) -> TestResult
where
    T: core::fmt::Debug + PartialEq,
{
    if actual == expected {
        Ok(())
    } else {
        Err(format!("{row}: expected {expected:?}, found {actual:?}").into())
    }
}

fn state(code: char) -> TestResult<StepState> {
    match code {
        'P' => Ok(StepState::Pending),
        'R' => Ok(StepState::Running),
        'K' => Ok(StepState::Skipped),
        'W' => Ok(StepState::Waiting),
        'A' => Ok(StepState::Asking),
        'C' => Ok(StepState::Cancelled),
        'S' => Ok(StepState::Succeeded),
        'F' => Ok(StepState::Failed),
        other => Err(format!("unexpected step code {other}").into()),
    }
}

fn work(step: u16, handler: Option<u16>) -> CompiledNode {
    let mut work = node(
        StepIdx::new(step),
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::new(2)),
        Some(StepIdx::new(step.saturating_add(1))),
    );
    if let Some(handler) = handler {
        work.routing.error = ErrorRouting::Handler {
            handler: StepIdx::new(handler),
            error_slot: None,
        };
    }
    work
}

/// The lane of LaneRearm.tla: three steps of work, then the lane end.
fn lane(first_handler: u16) -> TestResult<CompiledWorkflow> {
    let owner = StepIdx::ZERO;
    let join = StepIdx::new(5);
    let output = SlotIdx::new(3);
    let nodes = [
        node(
            owner,
            CompiledNodeKind::ForEachConcurrentStart {
                input: SlotIdx::ZERO,
                item_slot: SlotIdx::new(1),
                limit: 4.into(),
                at_once: 2.into(),
                body: StepIdx::new(1),
                join,
            },
            None,
            None,
        ),
        work(1, Some(first_handler)),
        work(2, Some(3)),
        work(3, None),
        node(
            StepIdx::new(LANE_END),
            CompiledNodeKind::ConcurrentLaneEnd {
                owner,
                result: Some(SlotIdx::new(2)),
            },
            None,
            Some(join),
        ),
        node(
            join,
            CompiledNodeKind::ConcurrentGroupJoin { owner },
            Some(output),
            Some(StepIdx::new(6)),
        ),
        node(
            StepIdx::new(6),
            CompiledNodeKind::Finish { result: output },
            None,
            None,
        ),
    ];
    Ok(try_from_parts_detected(WorkflowParts {
        name: "lane".into(),
        digest: WorkflowDigest::from_bytes([0; 32]),
        semantic_source_identity: None,
        source_metadata: None,
        nodes: Box::from(nodes),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([ConstValue::I64(7)]),
        slot_count: 4,
        symbols_count: 0,
        entry: owner,
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
        input_slots: Box::from([CompiledInputSlot {
            slot: SlotIdx::ZERO,
            kind: InputSlotKind::Any,
            constraint: CompiledInputConstraint::required(),
        }]),
    })?)
}

fn lane_states(frame: &RunFrame) -> TestResult<Vec<StepState>> {
    (1..=LANE_END)
        .map(|step| Ok(frame.step_state(StepIdx::new(step))?))
        .collect()
}

fn frame_with(states: &[StepState]) -> TestResult<RunFrame> {
    let mut frame = RunFrame::new(RunId::new(1), StepIdx::new(1), 7, 4)?;
    frame.mark_succeeded(StepIdx::ZERO)?;
    for (step, state) in (1..=LANE_END).zip(states) {
        if matches!(state, StepState::Waiting | StepState::Asking) {
            frame.write_step_state(StepIdx::new(step), StepState::Running)?;
        }
        frame.write_step_state(StepIdx::new(step), *state)?;
    }
    Ok(frame)
}

#[test]
fn lane_rearm_replays_tlc_decisions() -> TestResult {
    let fixture = include_str!("../../../tests/fixtures/lane_rearm.txt");
    let mut replayed = 0_usize;
    for row in fixture.lines() {
        let fields = row.split('|').collect::<Vec<_>>();
        let [first_handler, before, after] = fields.as_slice() else {
            return Err(format!("malformed lane row: {row}").into());
        };
        let plan = lane(first_handler.parse()?)?;
        let before = before.chars().map(state).collect::<TestResult<Vec<_>>>()?;
        let mut frame = frame_with(&before)?;
        let rearmed = frame.rearm_concurrent_lane(&plan, StepIdx::new(LANE_END));
        let expected = if *after == "refused" {
            before
        } else {
            after.chars().map(state).collect::<TestResult<Vec<_>>>()?
        };
        ensure_equal(rearmed.is_err(), *after == "refused", row)?;
        ensure_equal(lane_states(&frame)?, expected, row)?;
        replayed = replayed.checked_add(1).ok_or("row count overflow")?;
    }
    ensure_equal(replayed, 54, "row count")
}

#[test]
fn lane_rearm_decides_every_step_state() -> TestResult {
    let cases = [
        (StepState::Succeeded, false, LaneRearm::Pending),
        (StepState::Succeeded, true, LaneRearm::Pending),
        (StepState::Failed, true, LaneRearm::Pending),
        (StepState::Failed, false, LaneRearm::Refuse),
        (StepState::Pending, false, LaneRearm::Keep),
        (StepState::Pending, true, LaneRearm::Keep),
        (StepState::Running, false, LaneRearm::Keep),
    ];
    for (state, handled, expected) in cases {
        ensure_equal(lane_rearm(state, handled), expected, &format!("{state:?}"))?;
    }
    Ok(())
}

#[test]
fn a_handler_proves_a_recovery_only_inside_the_region() -> TestResult {
    let cases = [
        (true, StepState::Succeeded, ChainStep::Recovered),
        (true, StepState::Failed, ChainStep::Follow),
        (true, StepState::Pending, ChainStep::Unrecovered),
        (true, StepState::Skipped, ChainStep::Unrecovered),
        (false, StepState::Succeeded, ChainStep::Unrecovered),
        (false, StepState::Failed, ChainStep::Unrecovered),
    ];
    for (owned, handler, expected) in cases {
        ensure_equal(
            chain_step(owned, handler),
            expected,
            &format!("{handler:?}"),
        )?;
    }
    Ok(())
}

fn edge_decision(code: &str) -> TestResult<LaneRearm> {
    match code {
        "keep" => Ok(LaneRearm::Keep),
        "pending" => Ok(LaneRearm::Pending),
        "refuse" => Ok(LaneRearm::Refuse),
        _ => Err(format!("unknown edge decision {code}").into()),
    }
}

#[test]
fn lane_rearm_replays_tlc_edges() -> TestResult {
    let plan = lane(2)?;
    let mut seen = std::collections::BTreeSet::new();
    for row in include_str!("../../../tests/fixtures/lane_rearm_edges.txt").lines() {
        let fields = row.split('|').collect::<Vec<_>>();
        let [pc, end, before, decision, outcome, after] = fields.as_slice() else {
            return Err(format!("malformed edge {row}").into());
        };
        let states = |word: &str| word.chars().map(state).collect::<TestResult<Vec<_>>>();
        let input = states(before)?;
        let [_, work, handler, _] = input.as_slice() else {
            return Err(row.into());
        };
        let actual = lane_rearm(*work, *handler == StepState::Succeeded);
        ensure_equal(actual, edge_decision(decision)?, row)?;
        replay_edge(
            &plan,
            pc.parse()?,
            end.parse()?,
            &input,
            outcome,
            states(after)?,
            row,
        )?;
        ensure_equal(seen.insert((*pc, *end, *before)), true, row)?;
    }
    ensure_equal(seen.len(), 19, "lane edges")
}

fn replay_edge(
    plan: &CompiledWorkflow,
    pc: u16,
    end: u16,
    input: &[StepState],
    outcome: &str,
    expected: Vec<StepState>,
    row: &str,
) -> TestResult {
    use crate::errors::CoreError;
    let mut frame = frame_with(input)?;
    frame.set_pc(StepIdx::new(pc))?;
    let result = frame.rearm_concurrent_lane(plan, StepIdx::new(end));
    match (outcome, result) {
        ("ok", Ok(())) => (),
        ("refuse", Err(CoreError::InternalInvariantViolation { reason }))
            if reason == "unhandled failure inside a concurrent lane".into() =>
        {
            ()
        }
        ("invalid", Err(CoreError::InvalidProgramCounter { step })) if step.get() == end => (),
        other => return Err(format!("{row}: unexpected {other:?}").into()),
    }
    ensure_equal(frame.pc(), StepIdx::new(pc), row)?;
    ensure_equal(frame.step_state(StepIdx::ZERO)?, StepState::Succeeded, row)?;
    ensure_equal(lane_states(&frame)?, expected, row)
}
