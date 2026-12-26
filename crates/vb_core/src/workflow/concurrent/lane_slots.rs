//! Lanes run in the frame of their parent, one after another, while slot flow gives the
//! parent back the facts it had before the group. Both hold only when no lane writes a
//! slot that is assigned outside of it.
use super::concurrent_ownership::LaneOwner;
use super::slot_writes::written;
use crate::ids::{SlotIdx, StepIdx};
use crate::workflow::{
    CompiledNode, CompiledNodeKind as K, ContractResource, WorkflowError, WorkflowParts,
};
use std::collections::HashMap;

/// Who assigns a slot in a scope; the run itself assigns its inputs.
type Writers = HashMap<(SlotIdx, LaneOwner), StepIdx>;

pub(super) fn validate(parts: &WorkflowParts, owners: &[LaneOwner]) -> Result<(), WorkflowError> {
    let mut writers = Writers::new();
    writers.try_reserve(parts.nodes.len()).map_err(|_| {
        WorkflowError::ResourceContractExceeded {
            resource: ContractResource::LoopRegions,
        }
    })?;
    for input in &parts.input_slots {
        writers.insert((input.slot, None), parts.entry);
    }
    for node in &parts.nodes {
        for slot in written(node) {
            writers
                .entry((slot, scope(owners, node, slot)?))
                .or_insert(node.id);
        }
    }
    parts.nodes.iter().try_for_each(|node| {
        check(node, owners, &writers)?;
        keeps_its_list(parts, node)
    })
}

/// Every lane reads its item from the input, and the start clears the output of the join.
fn keeps_its_list(parts: &WorkflowParts, node: &CompiledNode) -> Result<(), WorkflowError> {
    let K::ForEachConcurrentStart { input, join, .. } = node.kind else {
        return Ok(());
    };
    let output = super::concurrent_pair::at(parts, join)?.output.slot();
    if output == Some(input) {
        return Err(WorkflowError::LaneSlotForeignWrite {
            assigned: join,
            writer: node.id,
            slot: input,
        });
    }
    Ok(())
}

fn check(
    node: &CompiledNode,
    owners: &[LaneOwner],
    writers: &Writers,
) -> Result<(), WorkflowError> {
    for slot in written(node) {
        let mut lane = scope(owners, node, slot)?;
        for _ in 0..owners.len() {
            let Some((group, _)) = lane else {
                break;
            };
            lane = owner_of(owners, group)?;
            if let Some(outside) = writers.get(&(slot, lane)) {
                return Err(WorkflowError::LaneSlotForeignWrite {
                    assigned: *outside,
                    writer: node.id,
                    slot,
                });
            }
        }
    }
    Ok(())
}

/// The lane whose passes see the write. A parallel `for_each` writes the item for its lane.
fn scope(
    owners: &[LaneOwner],
    node: &CompiledNode,
    slot: SlotIdx,
) -> Result<LaneOwner, WorkflowError> {
    match node.kind {
        K::ForEachConcurrentStart {
            item_slot, body, ..
        } if item_slot == slot => Ok(Some((node.id, body))),
        _ => owner_of(owners, node.id),
    }
}

fn owner_of(owners: &[LaneOwner], step: StepIdx) -> Result<LaneOwner, WorkflowError> {
    owners
        .get(step.as_usize())
        .copied()
        .ok_or(WorkflowError::StepOutOfBounds { step })
}
