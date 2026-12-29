use super::*;
use vb_core::ids::{BranchCount, BranchIdx, ConstIdx};
use vb_core::workflow::{CompiledNode, CompiledNodeKind as K, CompiledWorkflow, SlotBranch};

type Check = Result<(), Box<dyn std::error::Error>>;

fn n(id: u16, kind: K, output: Option<u16>, next: Option<u16>) -> CompiledNode {
    vb_core::workflow::node(
        StepIdx::new(id),
        kind,
        output.map(SlotIdx::new),
        next.map(StepIdx::new),
    )
}

fn record(name: &str, step: StepIdx, nodes: Vec<CompiledNode>) -> Check {
    let mut parts = finished_workflow().ok_or("base workflow")?.to_parts();
    parts.nodes = nodes.into_boxed_slice();
    parts.slot_count = 5;
    let workflow = CompiledWorkflow::try_from_parts(parts)?;
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut shard = Shard::new_with_journal(small_config(), journal.clone())?;
    shard.enqueue(ShardCommand::SubmitWithContracts {
        run: RunId::new(1),
        workflow,
        caps: CapabilitySet::empty(),
        action_contracts: Box::new([]),
    })?;
    for _ in 0..4 {
        shard.tick()?;
    }
    let events = journal.snapshot()?;
    check_condition!(
        matches!(events.last(), Some(RuntimeJournalEvent::RunFinished { .. })),
        "{name}: {events:?}"
    );
    check_step(name, step, &events).map_err(|e| e.to_string())?;
    Ok(())
}

fn set(id: u16, slot: u16, next: u16) -> CompiledNode {
    n(
        id,
        K::SetConst {
            value: ConstIdx::new(0),
        },
        Some(slot),
        Some(next),
    )
}
fn finish(id: u16, result: SlotIdx) -> CompiledNode {
    n(id, K::Finish { result }, None, None)
}

#[test]
fn choose() -> Check {
    let branch = SlotBranch {
        condition: SlotIdx::ZERO,
        target: StepIdx::new(3),
    };
    let kind = K::ChooseSlot {
        branches: Box::new([branch]),
        otherwise: Some(StepIdx::new(2)).into(),
    };
    record(
        "choose",
        StepIdx::new(1),
        vec![
            set(0, 0, 1),
            n(1, kind, None, None),
            n(2, K::Nop, None, Some(3)),
            finish(3, SlotIdx::ZERO),
        ],
    )
}

fn loop_run(name: &str, start: K, latch: K, latch_output: Option<u16>, next: Option<u16>) -> Check {
    let list = K::BuildList {
        items: Box::new([SlotIdx::ZERO]),
    };
    record(
        name,
        StepIdx::new(2),
        vec![
            set(0, 0, 1),
            n(1, list, Some(1), Some(2)),
            n(2, start, Some(2), None),
            n(3, K::Nop, None, Some(4)),
            n(4, latch, latch_output, next),
            finish(5, SlotIdx::ZERO),
        ],
    )
}
const BODY: StepIdx = StepIdx::new(3);
const DONE: StepIdx = StepIdx::new(5);
const INPUT: SlotIdx = SlotIdx::new(1);
const CURSOR: SlotIdx = SlotIdx::new(2);
const ITEM: SlotIdx = SlotIdx::new(3);
#[test]
fn for_each() -> Check {
    loop_run(
        "for_each",
        K::ForEachStart {
            input: INPUT,
            item_slot: ITEM,
            limit: 2.into(),
            body: BODY,
            done: DONE,
        },
        K::ForEachNext {
            iterator_slot: CURSOR,
            body: BODY,
            done: DONE,
        },
        Some(3),
        None,
    )
}
#[test]
fn aggregate() -> Check {
    loop_run(
        "aggregate",
        K::ReduceStart {
            input: INPUT,
            accumulator: ITEM,
            initial: ConstIdx::new(0),
            limit: 2,
            body: BODY,
            done: DONE,
        },
        K::ReduceNext {
            iterator_slot: CURSOR,
            accumulator: ITEM,
            body: BODY,
            done: DONE,
        },
        Some(1),
        None,
    )
}
#[test]
fn collect() -> Check {
    loop_run(
        "collect",
        K::CollectStart {
            source: INPUT,
            limit: 2.into(),
            page_size: 1,
            body: BODY,
            done: DONE,
        },
        K::CollectNext {
            collector_slot: CURSOR,
            body: BODY,
            done: DONE,
        },
        None,
        None,
    )
}
#[test]
fn repeat() -> Check {
    loop_run(
        "repeat",
        K::RepeatStart {
            max_attempts: 1u16.into(),
            body: BODY,
            done: DONE,
        },
        K::RepeatCheck {
            attempt_slot: CURSOR,
            done: DONE,
        },
        None,
        Some(3),
    )
}
#[test]
fn parallel() -> Check {
    let join = StepIdx::new(5);
    let accumulator = SlotIdx::ZERO;
    let branch = |i, entry| K::TogetherBranch {
        branch: BranchIdx::new(i),
        entry: StepIdx::new(entry),
        join,
        accumulator,
    };
    let start = K::TogetherStart {
        branches: Box::new([StepIdx::new(1), StepIdx::new(3)]),
        join,
    };
    let end = K::TogetherJoin {
        branch_count: BranchCount::new(2),
        accumulator,
    };
    record(
        "parallel",
        StepIdx::ZERO,
        vec![
            n(0, start, Some(0), None),
            n(1, branch(0, 2), None, None),
            set(2, 1, 3),
            n(3, branch(1, 4), Some(1), None),
            set(4, 2, 5),
            n(5, end, Some(2), Some(6)),
            finish(6, SlotIdx::new(2)),
        ],
    )
}
