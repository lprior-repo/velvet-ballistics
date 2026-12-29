use super::list_steps;
use crate::engine::types::{EvidenceCollector, RetryPolicy, RuntimeSignal};
use crate::primitives::collect::CollectStates;
use vb_core::engine::StepBudget;
use vb_core::ids::{ConstIdx, ExprIdx, RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::workflow::{
    CompiledNodeKind as K, CompiledWorkflow, ExprOp, ExprProgram, InputSlotKind, ResourceContract,
    WorkflowParts, node,
};
use vb_core::{CapabilitySet, SlotValue, ValueStore};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const SCANS: u16 = 4;

/// Four steps that each sum the same list, then the end.
fn sums() -> TestResult<CompiledWorkflow> {
    let list = SlotIdx::ZERO;
    let sum = SlotIdx::new(1);
    let mut nodes = (0..SCANS)
        .map(|index| {
            let next = Some(StepIdx::new(index + 1));
            node(
                StepIdx::new(index),
                K::EvalExpr {
                    expr: ExprIdx::new(0),
                },
                Some(sum),
                next,
            )
        })
        .collect::<Vec<_>>();
    nodes.push(node(
        StepIdx::new(SCANS),
        K::Finish { result: sum },
        None,
        None,
    ));
    Ok(CompiledWorkflow::try_from_parts(WorkflowParts {
        name: "scans".into(),
        digest: WorkflowDigest::from_bytes([3; 32]),
        semantic_source_identity: None,
        source_metadata: None,
        step_names: nodes.iter().map(|_| "".into()).collect(),
        nodes: nodes.into_boxed_slice(),
        expressions: Box::new([ExprProgram::try_from_ops(Box::from([
            ExprOp::LoadSlot(list),
            ExprOp::Sum,
        ]))?]),
        accessors: Box::default(),
        constants: Box::default(),
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::new([vb_core::CompiledInputSlot {
            slot: list,
            kind: InputSlotKind::List,
            constraint: vb_core::CompiledInputConstraint::required(),
        }]),
    })?)
}

/// Turns of `budget` steps until the run ends, over a list of `items` ones.
fn turns(items: usize, budget: u64) -> TestResult<u32> {
    let plan = sums()?;
    let mut store = ValueStore::with_max_slots(plan.resource_contract().max_slots);
    let list = store.insert_list(vec![SlotValue::I64(1); items])?;
    let mut run = vb_core::new_run_frame(RunId::new(1), &plan)?;
    run.write_slot(SlotIdx::ZERO, SlotValue::List(list))?;
    let mut collect = CollectStates::new();
    for turn in 1..=100 {
        let signal = super::super::loop_step::drive_deterministic_full(
            &plan,
            &mut run,
            &mut StepBudget::new(budget),
            &mut store,
            &[],
            RetryPolicy::NEVER,
            &mut EvidenceCollector::new(),
            &mut collect,
            &CapabilitySet::empty(),
            1,
        )?;
        if let RuntimeSignal::Finished(value) = signal {
            check_assert_eq!(value, SlotValue::I64(i64::try_from(items)?));
            return Ok(turn);
        }
        check_assert_eq!(signal, RuntimeSignal::StepBudgetExhausted);
    }
    Err("the run does not end".into())
}

#[test]
fn a_turn_pays_for_the_list_items_that_its_steps_read() -> TestResult {
    check_assert_eq!(turns(1_023, 10)?, 1);
    // One scan costs 60 steps, so a turn of ten steps holds one of them.
    check_assert_eq!(turns(61_440, 10)?, 5);
    check_assert_eq!(turns(61_440, 122)?, 3);
    check_assert_eq!(turns(61_440, 10_000)?, 1);
    Ok(())
}

#[test]
fn only_list_operations_are_charged() -> TestResult {
    let plan = sums()?;
    let mut store = ValueStore::new();
    store.insert_list(vec![SlotValue::Null; 2_048])?;
    let first = plan.node(StepIdx::ZERO).ok_or("node")?;
    let last = plan.node(StepIdx::new(SCANS)).ok_or("node")?;
    check_assert_eq!(list_steps(&plan, first, &store), 2);
    check_assert_eq!(list_steps(&plan, last, &store), 0);
    check_assert_eq!(list_steps(&plan, first, &ValueStore::new()), 0);
    let constant = node(
        StepIdx::ZERO,
        K::SetConst {
            value: ConstIdx::new(0),
        },
        None,
        None,
    );
    check_assert_eq!(list_steps(&plan, &constant, &store), 0);
    Ok(())
}
