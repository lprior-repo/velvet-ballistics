#![forbid(unsafe_code)]

use super::scalar_drive::{evidence_code, slots_code, state_code, taints_code};
use crate::engine::drive::drive_deterministic_full;
use crate::engine::types::RuntimeEngineError;
use crate::engine::types::{EvidenceCollector, RetryPolicy, RuntimeSignal};
use crate::primitives::collect::CollectStates;
use std::collections::BTreeSet;
use vb_core::capability::CapabilitySet;
use vb_core::engine::StepBudget;
use vb_core::frame::RunFrame;
use vb_core::ids::{
    BranchCount, BranchIdx, ConstIdx, ExprIdx, FanoutLimit, RunId, SlotIdx, StepIdx, WorkflowDigest,
};
use vb_core::value::{ConstValue, SlotValue, Taint};
use vb_core::value_store::ValueStore;
use vb_core::workflow::{
    CompiledNode, CompiledNodeKind as Kind, CompiledWorkflow, ExprOp, ExprProgram,
    ResourceContract, WorkflowParts, node,
};

const ROWS: &str = include_str!("../../../../tests/fixtures/parallel_drive.txt");

fn n(id: u16, kind: Kind, output: Option<u16>, next: Option<u16>) -> CompiledNode {
    node(
        StepIdx::new(id),
        kind,
        output.map(SlotIdx::new),
        next.map(StepIdx::new),
    )
}

fn compile(
    name: &str,
    nodes: Vec<CompiledNode>,
    constants: Vec<ConstValue>,
    expressions: Vec<ExprProgram>,
    slots: u16,
    concurrent: bool,
    inputs: Vec<vb_core::CompiledInputSlot>,
) -> Result<CompiledWorkflow, Box<dyn std::error::Error>> {
    let step_names = (0..nodes.len())
        .map(|id| format!("s{id}").into_boxed_str())
        .collect::<Vec<_>>()
        .into_boxed_slice();
    let parts = WorkflowParts {
        name: name.into(),
        digest: WorkflowDigest::from_bytes([0; 32]),
        semantic_source_identity: None,
        source_metadata: None,
        nodes: nodes.into_boxed_slice(),
        expressions: expressions.into_boxed_slice(),
        accessors: Box::new([]),
        constants: constants.into_boxed_slice(),
        slot_count: slots,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        resource_contract: ResourceContract::DEFAULT,
        step_names,
        input_slots: inputs.into_boxed_slice(),
    };
    Ok(if concurrent {
        CompiledWorkflow::try_from_concurrent_parts(parts)?
    } else {
        CompiledWorkflow::try_from_parts(parts)?
    })
}

fn legacy_together() -> Result<CompiledWorkflow, Box<dyn std::error::Error>> {
    compile(
        "parallel_drive_legacy_together",
        vec![
            n(
                0,
                Kind::TogetherStart {
                    branches: Box::new([StepIdx::new(1), StepIdx::new(3)]),
                    join: StepIdx::new(5),
                },
                Some(0),
                None,
            ),
            n(
                1,
                Kind::TogetherBranch {
                    branch: BranchIdx::new(0),
                    entry: StepIdx::new(2),
                    join: StepIdx::new(5),
                    accumulator: SlotIdx::new(0),
                },
                None,
                None,
            ),
            n(
                2,
                Kind::SetConst {
                    value: ConstIdx::new(0),
                },
                Some(1),
                Some(3),
            ),
            n(
                3,
                Kind::TogetherBranch {
                    branch: BranchIdx::new(1),
                    entry: StepIdx::new(4),
                    join: StepIdx::new(5),
                    accumulator: SlotIdx::new(0),
                },
                Some(1),
                None,
            ),
            n(
                4,
                Kind::SetConst {
                    value: ConstIdx::new(1),
                },
                Some(2),
                Some(5),
            ),
            n(
                5,
                Kind::TogetherJoin {
                    branch_count: BranchCount::new(2),
                    accumulator: SlotIdx::new(0),
                },
                Some(2),
                Some(6),
            ),
            n(
                6,
                Kind::Finish {
                    result: SlotIdx::new(2),
                },
                None,
                None,
            ),
        ],
        vec![ConstValue::I64(7), ConstValue::I64(9)],
        vec![],
        3,
        false,
        vec![],
    )
}

fn fixed_group(
    first_success: bool,
    fail_first: bool,
    fail_second: bool,
) -> Result<CompiledWorkflow, Box<dyn std::error::Error>> {
    let start_kind = if first_success {
        Kind::FirstSuccessStart {
            branches: Box::new([StepIdx::new(1), StepIdx::new(3)]),
            join: StepIdx::new(5),
        }
    } else {
        Kind::TogetherConcurrentStart {
            branches: Box::new([StepIdx::new(1), StepIdx::new(3)]),
            join: StepIdx::new(5),
        }
    };
    let mut nodes = vec![n(0, start_kind, None, None)];
    if fail_first {
        nodes.push(n(
            1,
            Kind::EvalExpr {
                expr: ExprIdx::new(0),
            },
            Some(0),
            Some(2),
        ));
    } else {
        nodes.push(n(
            1,
            Kind::SetConst {
                value: ConstIdx::new(0),
            },
            Some(0),
            Some(2),
        ));
    }
    nodes.push(n(
        2,
        Kind::ConcurrentLaneEnd {
            owner: StepIdx::ZERO,
            result: Some(SlotIdx::ZERO),
        },
        None,
        Some(5),
    ));
    nodes.push(n(
        3,
        if fail_second {
            Kind::EvalExpr {
                expr: ExprIdx::new(0),
            }
        } else {
            Kind::SetConst {
                value: ConstIdx::new(2),
            }
        },
        Some(1),
        Some(4),
    ));
    nodes.push(n(
        4,
        Kind::ConcurrentLaneEnd {
            owner: StepIdx::ZERO,
            result: Some(SlotIdx::new(1)),
        },
        None,
        Some(5),
    ));
    nodes.push(n(
        5,
        Kind::ConcurrentGroupJoin {
            owner: StepIdx::ZERO,
        },
        Some(2),
        Some(6),
    ));
    nodes.push(n(
        6,
        Kind::Finish {
            result: SlotIdx::new(2),
        },
        None,
        None,
    ));
    let expressions = if fail_first {
        vec![ExprProgram::try_from_ops(Box::new([
            ExprOp::LoadConst(ConstIdx::new(0)),
            ExprOp::LoadConst(ConstIdx::new(1)),
            ExprOp::Div,
        ]))?]
    } else {
        vec![]
    };
    compile(
        if fail_first {
            "parallel_drive_first_success_failure"
        } else if first_success {
            "parallel_drive_first_success"
        } else {
            "parallel_drive_together_concurrent"
        },
        nodes,
        vec![ConstValue::I64(7), ConstValue::I64(0), ConstValue::I64(9)],
        expressions,
        3,
        true,
        vec![],
    )
}

fn concurrent_foreach() -> Result<(CompiledWorkflow, Vec<SlotValue>), Box<dyn std::error::Error>> {
    let input = vb_core::CompiledInputSlot {
        slot: SlotIdx::ZERO,
        kind: vb_core::InputSlotKind::Any,
        constraint: vb_core::CompiledInputConstraint::required(),
    };
    let plan = compile(
        "parallel_drive_foreach",
        vec![
            n(
                0,
                Kind::ForEachConcurrentStart {
                    input: SlotIdx::ZERO,
                    item_slot: SlotIdx::new(1),
                    limit: FanoutLimit::new(2),
                    at_once: BranchCount::new(2),
                    body: StepIdx::new(1),
                    join: StepIdx::new(3),
                },
                None,
                None,
            ),
            n(
                1,
                Kind::Copy {
                    source: SlotIdx::new(1),
                },
                Some(2),
                Some(2),
            ),
            n(
                2,
                Kind::ConcurrentLaneEnd {
                    owner: StepIdx::ZERO,
                    result: Some(SlotIdx::new(2)),
                },
                None,
                Some(3),
            ),
            n(
                3,
                Kind::ConcurrentGroupJoin {
                    owner: StepIdx::ZERO,
                },
                Some(3),
                Some(4),
            ),
            n(
                4,
                Kind::Finish {
                    result: SlotIdx::new(3),
                },
                None,
                None,
            ),
        ],
        vec![],
        vec![],
        4,
        true,
        vec![input],
    )?;
    Ok((plan, vec![SlotValue::I64(7), SlotValue::I64(9)]))
}

type TestResult<T> = Result<T, Box<dyn std::error::Error>>;

fn aggregate(run: &RunFrame, store: &ValueStore, slot: SlotIdx) -> TestResult<String> {
    match run.read_slot(slot) {
        Err(vb_core::CoreError::SlotUninitialized { slot: missing }) if missing == slot => {
            Ok("-".into())
        }
        Ok(SlotValue::I64(value)) => Ok(value.to_string()),
        Ok(SlotValue::List(id)) => {
            let items = store
                .list_items_with_taint(*id)?
                .map(|item| match item {
                    (SlotValue::Null, Taint::Clean) => Ok("null".to_string()),
                    (SlotValue::I64(value), Taint::Clean) => Ok(value.to_string()),
                    other => Err(format!("unexpected lane result {other:?}")),
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(format!("[{}]", items.join(",")))
        }
        other => Err(format!("unexpected group slot {other:?}").into()),
    }
}

fn kind_name(kind: &Kind) -> TestResult<&'static str> {
    Ok(match kind {
        Kind::TogetherStart { .. } => "TogetherStart",
        Kind::TogetherBranch { .. } => "TogetherBranch",
        Kind::TogetherJoin { .. } => "TogetherJoin",
        Kind::ForEachConcurrentStart { .. } => "ForEachConcurrentStart",
        Kind::TogetherConcurrentStart { .. } => "TogetherConcurrentStart",
        Kind::FirstSuccessStart { .. } => "FirstSuccessStart",
        Kind::ConcurrentLaneEnd { .. } => "ConcurrentLaneEnd",
        Kind::ConcurrentGroupJoin { .. } => "ConcurrentGroupJoin",
        Kind::SetConst { .. } => "SetConst",
        Kind::Copy { .. } => "Copy",
        Kind::EvalExpr { .. } => "EvalExpr",
        Kind::Finish { .. } => "Finish",
        other => return Err(format!("unmapped lane step {other:?}").into()),
    })
}

fn drive_case(case: &str, rows: &mut BTreeSet<&str>) -> TestResult<()> {
    let (plan, input_values) = match case {
        "legacy" => (legacy_together()?, None),
        "foreach" => {
            let (plan, values) = concurrent_foreach()?;
            (plan, Some(values))
        }
        "together" | "budget" => (fixed_group(false, false, false)?, None),
        "first" => (fixed_group(true, false, false)?, None),
        "fallback" => (fixed_group(true, true, false)?, None),
        "all_failed" => (fixed_group(true, true, true)?, None),
        other => return Err(format!("unknown model case {other}").into()),
    };
    let mut run = RunFrame::new(
        RunId::new(1),
        StepIdx::ZERO,
        plan.node_count(),
        plan.slot_count(),
    )?;
    let mut store = ValueStore::new();
    if let Some(values) = input_values {
        let list = store.insert_list(values.into_boxed_slice())?;
        run.write_slot(SlotIdx::ZERO, SlotValue::List(list))?;
    }
    let mut evidence = EvidenceCollector::new();
    let mut collect = CollectStates::new();
    let cursor = SlotIdx::new(match case {
        "legacy" => 0,
        "foreach" => 3,
        _ => 2,
    });
    for turn in 0..10 {
        let pc = run.pc();
        let kind = kind_name(&plan.node(pc).ok_or("missing lane node")?.kind)?;
        let mut budget = StepBudget::new(u64::from(case != "budget"));
        let signal = drive_deterministic_full(
            &plan,
            &mut run,
            &mut budget,
            &mut store,
            &[],
            RetryPolicy::NEVER,
            &mut evidence,
            &mut collect,
            &CapabilitySet::empty(),
            1,
        );
        if budget.remaining() != 0 {
            return Err(format!("unconsumed budget {case} at {pc:?}").into());
        }
        let outcome = match signal {
            Ok(RuntimeSignal::StepBudgetExhausted) if case == "budget" => "refused",
            Ok(RuntimeSignal::StepBudgetExhausted) => "cut",
            Ok(RuntimeSignal::Finished(value)) if value == *run.read_slot(cursor)? => "finished",
            Err(RuntimeEngineError::Core(vb_core::CoreError::InternalInvariantViolation {
                reason,
            })) if case == "all_failed"
                && reason.as_str() == "first success group had no successful lane" =>
            {
                "failed"
            }
            other => return Err(format!("{case} at {pc:?}: {other:?}").into()),
        };
        let row = format!(
            "{kind}|{case}|{turn}|{}|{}|{}|{}|{}|{}|{}|{}|{outcome}|{}",
            pc.get(),
            run.pc().get(),
            run.executed(),
            run.parallel_in_flight(),
            state_code(&run),
            slots_code(&run),
            taints_code(&run),
            aggregate(&run, &store, cursor)?,
            evidence_code(&evidence.drain())?
        );
        if !rows.remove(row.as_str()) {
            let prefix = format!("{kind}|{case}|{turn}|");
            return Err(format!(
                "unexpected parallel step {row}, expected {:?}",
                rows.iter().find(|line| line.starts_with(&prefix))
            )
            .into());
        }
        if outcome != "cut" {
            return Ok(());
        }
    }
    Err(format!("{case} did not terminate").into())
}

#[test]
fn parallel_drive_replays_tlc_edges() -> TestResult<()> {
    active_first_success_end()?;
    uninterrupted("first")?;
    uninterrupted("together")?;
    let mut rows: BTreeSet<_> = ROWS.lines().collect();
    if !rows.iter().copied().eq(ROWS.lines()) {
        return Err("noncanonical parallel fixture".into());
    }
    for case in [
        "legacy",
        "foreach",
        "together",
        "first",
        "fallback",
        "all_failed",
        "budget",
    ] {
        drive_case(case, &mut rows)?;
    }
    if !rows.is_empty() {
        return Err(format!("unreplayed parallel steps {rows:?}").into());
    }
    Ok(())
}
// A single grant spanning whole lanes must converge on the same Finish
// projection as the one-step cuts. Begin/settle ordering is grant-specific.
fn uninterrupted(case: &str) -> TestResult<()> {
    let plan = fixed_group(case == "first", false, false)?;
    let mut run = RunFrame::new(
        RunId::new(1),
        StepIdx::ZERO,
        plan.node_count(),
        plan.slot_count(),
    )?;
    let mut store = ValueStore::new();
    let mut budget = StepBudget::new(16);
    let signal = drive_deterministic_full(
        &plan,
        &mut run,
        &mut budget,
        &mut store,
        &[],
        RetryPolicy::NEVER,
        &mut EvidenceCollector::new(),
        &mut CollectStates::new(),
        &CapabilitySet::empty(),
        1,
    )?;
    let cursor = SlotIdx::new(2);
    check_condition!(
        matches!(signal, RuntimeSignal::Finished(value) if value == *run.read_slot(cursor)?)
    );
    let prefix = format!("Finish|{case}|");
    let finish = ROWS
        .lines()
        .find(|row| row.starts_with(&prefix))
        .ok_or("missing Finish")?;
    let projection = format!(
        "{}|{}|{}|{}|{}|{}|{}|finished",
        run.pc().get(),
        run.executed(),
        run.parallel_in_flight(),
        state_code(&run),
        slots_code(&run),
        taints_code(&run),
        aggregate(&run, &store, cursor)?
    );
    check_assert_eq!(
        finish
            .split('|')
            .skip(4)
            .take(8)
            .collect::<Vec<_>>()
            .join("|"),
        projection
    );
    // The convenience driver owns its store, but must preserve the frame and grant.
    let mut wrapped = RunFrame::new(
        RunId::new(1),
        StepIdx::ZERO,
        plan.node_count(),
        plan.slot_count(),
    )?;
    let mut grant = StepBudget::new(16);
    let outcome = crate::engine::drive_with_actions(
        &plan,
        &mut wrapped,
        &mut grant,
        &[],
        RetryPolicy::NEVER,
    )?;
    check_condition!(
        matches!(outcome, RuntimeSignal::Finished(value) if value == *run.read_slot(cursor)?)
    );
    check_assert_eq!(wrapped, run);
    check_assert_eq!(grant.remaining(), budget.remaining());
    Ok(())
}

// In an uninterrupted lane the outer group writes the join again. Observe
// the dispatch boundary too, before that second write can mask a missed jump.
fn active_first_success_end() -> TestResult<()> {
    use crate::engine::drive::DriveState;
    use crate::engine::execute::{NodeDispatchContext, execute_node_deferred};
    let row = ROWS
        .lines()
        .find(|r| r.starts_with("ConcurrentLaneEnd|first|"))
        .ok_or("missing first-success end")?;
    let mut fields = row.split('|').skip(3);
    let pc = StepIdx::new(fields.next().ok_or("missing lane pc")?.parse()?);
    let join = StepIdx::new(fields.next().ok_or("missing join")?.parse()?);
    let plan = fixed_group(true, false, false)?;
    let mut run = RunFrame::new(RunId::new(1), pc, plan.node_count(), plan.slot_count())?;
    let mut drive = DriveState::new();
    check_assert_eq!(drive.enter_concurrent_lane(StepIdx::ZERO), None);
    let mut expected = run.clone();
    expected.set_pc(join)?;
    let result = execute_node_deferred(NodeDispatchContext {
        plan: &plan,
        run: &mut run,
        store: &mut ValueStore::new(),
        node: plan.node(pc).ok_or("missing lane end")?,
        contracts: &[],
        retry_policy: RetryPolicy::NEVER,
        collect_states: &mut CollectStates::new(),
        granted: &CapabilitySet::empty(),
        state_run_attempt: 1,
        budget: None,
        evidence: None,
        drive_state: Some(&mut drive),
    })?;
    check_condition!(matches!(result, RuntimeSignal::Continue));
    check_assert_eq!(run, expected);
    check_assert_eq!(drive.active_concurrent_lane(), Some(StepIdx::ZERO));
    Ok(())
}

mod lane_scope;
