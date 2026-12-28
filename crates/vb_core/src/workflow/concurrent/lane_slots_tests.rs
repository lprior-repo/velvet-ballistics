use super::*;
use crate::ids::ConstIdx;
use crate::value::ConstValue;
use crate::workflow::CompiledWorkflow;

fn n(id: u16, kind: K, out: Option<u16>, next: Option<u16>) -> CompiledNode {
    node(
        StepIdx::new(id),
        kind,
        out.map(SlotIdx::new),
        next.map(StepIdx::new),
    )
}

fn set(id: u16, slot: u16) -> CompiledNode {
    let value = ConstIdx::new(0);
    n(
        id,
        K::SetConst { value },
        Some(slot),
        Some(id.saturating_add(1)),
    )
}

/// The parent sets slot 1, a lane sets `lane`, the parent sets `after` behind the join.
fn plan(lane: u16, after: u16) -> WorkflowParts {
    frames([1, lane, 5, 2, after])
}

fn frames([before, first, second, output, after]: [u16; 5]) -> WorkflowParts {
    let mut parts = build_parts();
    let owner = StepIdx::new(1);
    parts.nodes = Box::new([
        set(0, before),
        n(
            1,
            K::TogetherConcurrentStart {
                branches: Box::new([StepIdx::new(2), StepIdx::new(4)]),
                join: StepIdx::new(6),
            },
            None,
            None,
        ),
        set(2, first),
        n(
            3,
            K::ConcurrentLaneEnd {
                owner,
                result: None,
            },
            None,
            Some(6),
        ),
        set(4, second),
        n(
            5,
            K::ConcurrentLaneEnd {
                owner,
                result: None,
            },
            None,
            Some(6),
        ),
        n(6, K::ConcurrentGroupJoin { owner }, Some(output), Some(7)),
        set(7, after),
        n(
            8,
            K::Finish {
                result: SlotIdx::new(before),
            },
            None,
            None,
        ),
    ]);
    parts.constants = Box::new([ConstValue::I64(1)]);
    parts.slot_count = 6;
    parts
}

fn refused(parts: WorkflowParts) -> Option<(u16, u16, u16)> {
    match CompiledWorkflow::try_from_concurrent_parts(parts) {
        Err(WorkflowError::LaneSlotForeignWrite {
            assigned,
            writer,
            slot,
        }) => Some((assigned.get(), writer.get(), slot.get())),
        _ => None,
    }
}

/// Slot flow told the parent that slot 1 still held its own value after the join.
#[test]
fn a_lane_that_writes_a_slot_of_the_parent_is_refused() -> Result<(), Box<dyn std::error::Error>> {
    check_assert_eq!(refused(plan(1, 4)), Some((0, 2, 1)));
    check_assert_eq!(refused(plan(4, 4)), Some((7, 2, 4)));
    Ok(())
}

/// The runtime keeps the progress of the group in the output slot of the join.
#[test]
fn a_lane_that_writes_the_output_of_the_join_is_refused() -> Result<(), Box<dyn std::error::Error>>
{
    check_assert_eq!(refused(plan(2, 4)), Some((6, 2, 2)));
    Ok(())
}

#[test]
fn lanes_may_write_slots_of_their_own() -> Result<(), Box<dyn std::error::Error>> {
    CompiledWorkflow::try_from_concurrent_parts(plan(3, 4))?;
    CompiledWorkflow::try_from_concurrent_parts(plan(5, 4))?;
    Ok(())
}

#[test]
fn a_parallel_loop_may_not_put_its_results_over_its_list() -> Result<(), Box<dyn std::error::Error>>
{
    let mut parts = plan(3, 4);
    let start = parts.nodes.get_mut(1).ok_or("start")?;
    start.kind = K::ForEachConcurrentStart {
        input: SlotIdx::new(1),
        item_slot: SlotIdx::new(0),
        limit: 2.into(),
        at_once: 2.into(),
        body: StepIdx::new(2),
        join: StepIdx::new(4),
    };
    let list = parts.nodes.get_mut(0).ok_or("list")?;
    list.kind = K::BuildList {
        items: Box::new([]),
    };
    let join = parts.nodes.get(6).ok_or("join")?.clone();
    let lane_end = parts.nodes.get_mut(3).ok_or("lane end")?;
    lane_end.routing.next = Some(StepIdx::new(4)).into();
    for (id, output) in [(4_u16, 1_u16), (4, 2)] {
        let mut parts = parts.clone();
        let mut join = join.clone();
        join.id = StepIdx::new(id);
        join.output = Some(SlotIdx::new(output)).into();
        join.routing.next = Some(StepIdx::new(5)).into();
        *parts.nodes.get_mut(4).ok_or("join")? = join;
        *parts.nodes.get_mut(5).ok_or("after")? = n(5, K::Nop, None, Some(6));
        *parts.nodes.get_mut(6).ok_or("after")? = n(6, K::Nop, None, Some(7));
        let expected = (output == 1).then_some((4, 1, 1));
        check_assert_eq!(refused(parts.clone()), expected);
        check_assert_eq!(
            CompiledWorkflow::try_from_concurrent_parts(parts).is_ok(),
            output == 2
        );
    }
    Ok(())
}

/// Every plan of `specs/tla/LaneFrames.tla`: the parent keeps its slots exactly when the
/// constructor accepts the plan.
#[test]
fn lane_frames_replay_tlc_plans() -> Result<(), Box<dyn std::error::Error>> {
    let mut rows = 0;
    for line in include_str!("../../../tests/fixtures/lane_frames.txt").lines() {
        let (slots, verdict) = line.rsplit_once('|').ok_or("short row")?;
        let slots = slots
            .split('|')
            .map(str::parse)
            .collect::<Result<Vec<u16>, _>>()?;
        let parts = frames(slots.try_into().map_err(|_| "five slots")?);
        let result = CompiledWorkflow::try_from_concurrent_parts(parts.clone());
        match verdict {
            "Accepted" => check_condition!(result.is_ok(), "{line}: {result:?}"),
            _ => check_condition!(refused(parts).is_some(), "{line}: {result:?}"),
        }
        rows += 1;
    }
    check_assert_eq!(rows, 243);
    Ok(())
}
