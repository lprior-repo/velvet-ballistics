use super::{checked_success_iter, metadata};
use criterion::Criterion;
use std::hint::black_box;
use vb_core::workflow::node;
use vb_core::{
    BranchCount, BranchIdx, CapabilitySet, CompiledInputConstraint, CompiledInputSlot,
    CompiledNode, CompiledNodeKind, CompiledWorkflow, ConstIdx, ConstValue, ExprIdx, ExprOp,
    ExprProgram, FanoutLimit, InputSlotKind, ListId, MaxAttempts, ResourceContract, RunFrame,
    RunId, SlotIdx, SlotValue, StepBudget, StepIdx, ValueStore, WorkflowDigest, WorkflowParts,
    new_run_frame,
};
use vb_runtime::engine::drive::drive_deterministic_full;
use vb_runtime::engine::types::{EvidenceCollector, RetryPolicy, RuntimeSignal};
use vb_runtime::primitives::collect::CollectStates;

const TOGETHER_EXPECTED: [SlotValue; 2] = [SlotValue::I64(14), SlotValue::I64(33)];
const REDUCE_EXPECTED: [SlotValue; 3] = [SlotValue::I64(1), SlotValue::I64(2), SlotValue::I64(3)];
const COLLECT_EXPECTED: [SlotValue; 3] =
    [SlotValue::I64(10), SlotValue::I64(20), SlotValue::I64(30)];

const fn input_slot(value: u16, kind: InputSlotKind) -> CompiledInputSlot {
    CompiledInputSlot {
        slot: SlotIdx::new(value),
        kind,
        constraint: CompiledInputConstraint::required(),
    }
}

fn eval_add_slot_const(value: u16, constant: u16) -> Option<ExprProgram> {
    ExprProgram::try_from_ops(Box::from([
        ExprOp::LoadSlot(SlotIdx::new(value)),
        ExprOp::LoadConst(ConstIdx::new(constant)),
        ExprOp::Add,
    ]))
    .ok()
}

fn eval_add_slot_slot(left: u16, right: u16) -> Option<ExprProgram> {
    ExprProgram::try_from_ops(Box::from([
        ExprOp::LoadSlot(SlotIdx::new(left)),
        ExprOp::LoadSlot(SlotIdx::new(right)),
        ExprOp::Add,
    ]))
    .ok()
}

fn bench_node(i: u16, k: CompiledNodeKind, o: Option<u16>, n: Option<u16>) -> CompiledNode {
    node(StepIdx::new(i), k, o.map(SlotIdx::new), n.map(StepIdx::new))
}

fn together_branch(branch: u16, entry: u16, join: u16) -> CompiledNodeKind {
    CompiledNodeKind::TogetherBranch {
        branch: BranchIdx::from(branch),
        entry: StepIdx::new(entry),
        join: StepIdx::new(join),
        accumulator: SlotIdx::new(2),
    }
}

fn eval_expr(expr: ExprIdx) -> CompiledNodeKind {
    CompiledNodeKind::EvalExpr { expr }
}

fn finish(result: SlotIdx) -> CompiledNodeKind {
    CompiledNodeKind::Finish { result }
}

fn repeat_finish(result: SlotIdx) -> CompiledNodeKind {
    CompiledNodeKind::RepeatFinish { result }
}

fn reduce_finish(accumulator: SlotIdx) -> CompiledNodeKind {
    CompiledNodeKind::ReduceFinish { accumulator }
}

fn collect_finish(c: SlotIdx) -> CompiledNodeKind {
    CompiledNodeKind::CollectFinish { collector_slot: c }
}

fn iteration_workflow(
    name: &str,
    nodes: Box<[CompiledNode]>,
    expressions: Box<[ExprProgram]>,
    constants: Box<[ConstValue]>,
    input_slots: Box<[CompiledInputSlot]>,
) -> Option<CompiledWorkflow> {
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from(name),
        digest: WorkflowDigest::from_bytes([0x69; 32]),
        nodes,
        expressions,
        accessors: Box::from([]),
        constants,
        slot_count: 4,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::default(),
        input_slots,
    };
    CompiledWorkflow::try_from_parts(parts).ok()
}

fn iteration_benches<T>(
    c: &mut Criterion,
    group: &'static str,
    build: fn() -> Option<CompiledWorkflow>,
    seed: impl Fn(&mut RunFrame, &mut ValueStore) -> T,
    verify: impl Fn(RuntimeSignal, &ValueStore, T) -> bool,
) {
    let plan = build();
    let bench = format!("{group}_drive");
    let fixture = format!("{group}_raw_nodes");
    let mut active = c.benchmark_group(group);
    active.bench_function(
        metadata(&bench, fixture.as_bytes(), "surface=drive_loop"),
        |b| {
            checked_success_iter(b, &bench, || {
                let Some(plan) = black_box(&plan) else {
                    return false;
                };
                let mut store = ValueStore::new();
                let Ok(mut frame) = new_run_frame(RunId::new(1), plan) else {
                    return false;
                };
                let seeded = seed(&mut frame, &mut store);
                let mut budget = StepBudget::new(64);
                let mut evidence = EvidenceCollector::new();
                let mut states = CollectStates::new();
                match drive_deterministic_full(
                    plan,
                    &mut frame,
                    &mut budget,
                    &mut store,
                    &[],
                    RetryPolicy::NEVER,
                    &mut evidence,
                    &mut states,
                    &CapabilitySet::empty(),
                    1,
                ) {
                    Ok(signal) => verify(signal, &store, seeded),
                    Err(_) => false,
                }
            })
        },
    );
    active.finish();
}

fn repeat_plan() -> Option<CompiledWorkflow> {
    let repeat_start = CompiledNodeKind::RepeatStart {
        max_attempts: MaxAttempts::from(8u16),
        body: StepIdx::new(1),
        done: StepIdx::new(3),
    };
    let repeat_check = CompiledNodeKind::RepeatCheck {
        attempt_slot: SlotIdx::new(1),
        done: StepIdx::new(3),
    };
    iteration_workflow(
        "bench_iteration_repeat",
        Box::from([
            bench_node(0, repeat_start, Some(1), None),
            bench_node(1, eval_expr(ExprIdx::new(0)), Some(2), Some(2)),
            bench_node(2, repeat_check, None, Some(1)),
            bench_node(3, repeat_finish(SlotIdx::new(2)), Some(3), Some(4)),
            bench_node(4, finish(SlotIdx::new(3)), None, None),
        ]),
        Box::from([eval_add_slot_const(0, 0)?]),
        Box::from([ConstValue::I64(1)]),
        Box::from([input_slot(0, InputSlotKind::I64)]),
    )
}

fn together_plan() -> Option<CompiledWorkflow> {
    let together_start = CompiledNodeKind::TogetherStart {
        branches: Box::from([StepIdx::new(1), StepIdx::new(3)]),
        join: StepIdx::new(5),
    };
    let together_join = CompiledNodeKind::TogetherJoin {
        branch_count: BranchCount::from(2u16),
        accumulator: SlotIdx::new(2),
    };
    iteration_workflow(
        "bench_iteration_together",
        Box::from([
            bench_node(0, together_start, Some(2), None),
            bench_node(1, together_branch(0, 2, 5), None, None),
            bench_node(2, eval_expr(ExprIdx::new(0)), Some(3), Some(3)),
            bench_node(3, together_branch(1, 4, 5), Some(3), None),
            bench_node(4, eval_expr(ExprIdx::new(1)), Some(3), Some(5)),
            bench_node(5, together_join, Some(3), Some(6)),
            bench_node(6, finish(SlotIdx::new(3)), None, None),
        ]),
        Box::from([eval_add_slot_const(0, 0)?, eval_add_slot_const(1, 1)?]),
        Box::from([ConstValue::I64(3), ConstValue::I64(4)]),
        Box::from([
            input_slot(0, InputSlotKind::I64),
            input_slot(1, InputSlotKind::I64),
        ]),
    )
}

fn reduce_plan() -> Option<CompiledWorkflow> {
    let reduce_start = CompiledNodeKind::ReduceStart {
        limit: 8,
        input: SlotIdx::new(0),
        accumulator: SlotIdx::new(1),
        initial: ConstIdx::new(0),
        body: StepIdx::new(1),
        done: StepIdx::new(3),
    };
    let reduce_next = CompiledNodeKind::ReduceNext {
        iterator_slot: SlotIdx::new(2),
        accumulator: SlotIdx::new(1),
        body: StepIdx::new(1),
        done: StepIdx::new(3),
    };
    iteration_workflow(
        "bench_iteration_reduce",
        Box::from([
            bench_node(0, reduce_start, Some(2), None),
            bench_node(1, eval_expr(ExprIdx::new(0)), Some(1), Some(2)),
            bench_node(2, reduce_next, Some(0), None),
            bench_node(3, reduce_finish(SlotIdx::new(1)), Some(3), Some(4)),
            bench_node(4, finish(SlotIdx::new(3)), None, None),
        ]),
        Box::from([eval_add_slot_slot(0, 1)?]),
        Box::from([ConstValue::I64(0)]),
        Box::from([input_slot(0, InputSlotKind::List)]),
    )
}

fn collect_plan() -> Option<CompiledWorkflow> {
    let collect_start = CompiledNodeKind::CollectStart {
        source: SlotIdx::new(0),
        limit: FanoutLimit::from(8u32),
        page_size: 1,
        body: StepIdx::new(1),
        done: StepIdx::new(3),
    };
    let collect_next = CompiledNodeKind::CollectNext {
        collector_slot: SlotIdx::new(1),
        body: StepIdx::new(1),
        done: StepIdx::new(3),
    };
    iteration_workflow(
        "bench_iteration_collect",
        Box::from([
            bench_node(0, collect_start, Some(1), None),
            bench_node(1, eval_expr(ExprIdx::new(0)), Some(2), Some(2)),
            bench_node(2, collect_next, None, None),
            bench_node(3, collect_finish(SlotIdx::new(1)), Some(3), Some(4)),
            bench_node(4, finish(SlotIdx::new(3)), None, None),
        ]),
        Box::from([eval_add_slot_const(2, 0)?]),
        Box::from([ConstValue::I64(1)]),
        Box::from([
            input_slot(0, InputSlotKind::List),
            input_slot(2, InputSlotKind::I64),
        ]),
    )
}

pub(super) fn benches(c: &mut Criterion) {
    iteration_benches(
        c,
        "iteration_repeat",
        repeat_plan,
        |frame, _store| {
            frame
                .write_slot(SlotIdx::new(0), SlotValue::I64(10))
                .is_ok()
        },
        |signal, _store, _seeded| matches!(signal, RuntimeSignal::Finished(SlotValue::I64(11))),
    );
    iteration_benches(
        c,
        "iteration_together",
        together_plan,
        |frame, _store| {
            let _left = frame.write_slot(SlotIdx::new(0), SlotValue::I64(11));
            let _right = frame.write_slot(SlotIdx::new(1), SlotValue::I64(29));
        },
        |signal, store, _| matches!(signal, RuntimeSignal::Finished(SlotValue::List(id)) if store.list(id).is_ok_and(|items| items == TOGETHER_EXPECTED.as_slice())),
    );
    iteration_benches(
        c,
        "iteration_reduce",
        reduce_plan,
        |frame, store| {
            let Ok(source) = store.insert_list(REDUCE_EXPECTED.to_vec().into_boxed_slice()) else {
                return ListId::new(0);
            };
            let _seeded = frame.write_slot(SlotIdx::new(0), SlotValue::List(source));
            source
        },
        |signal, _store, _source| matches!(signal, RuntimeSignal::Finished(SlotValue::I64(6))),
    );
    iteration_benches(
        c,
        "iteration_collect",
        collect_plan,
        |frame, store| {
            let Ok(source) = store.insert_list(COLLECT_EXPECTED.to_vec().into_boxed_slice()) else {
                return ListId::new(0);
            };
            let _seeded = frame.write_slot(SlotIdx::new(0), SlotValue::List(source));
            let _scratch = frame.write_slot(SlotIdx::new(2), SlotValue::I64(0));
            source
        },
        |signal, store, source| matches!(signal, RuntimeSignal::Finished(SlotValue::List(id)) if id == source && store.list(id).is_ok_and(|items| items == COLLECT_EXPECTED.as_slice())),
    );
}
