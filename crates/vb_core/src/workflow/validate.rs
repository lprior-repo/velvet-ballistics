#![forbid(unsafe_code)]

use super::forward_edges::validate_forward_edges;
use super::repeat_counter_ownership;
use super::resource_limits::validate_resource_contract;
use super::traversal::validate_reachability;
use super::validate_node_kind::validate_node_kind;
use super::validate_refs::{
    validate_accessor_paths, validate_accessors, validate_build_object_symbols,
    validate_constants_symbols, validate_expressions, validate_optional_slot,
    validate_optional_step, validate_step,
};
use super::{
    CompiledInputConstraint, CompiledNode, CompiledNodeKind, ContractResource,
    InputConstraintIssue, WorkflowError, WorkflowParts,
};
use crate::ids::{SlotIdx, StepIdx};
mod local_resources;

pub(super) fn validate_parts(parts: &WorkflowParts) -> Result<(), WorkflowError> {
    if parts.nodes.is_empty() {
        return Err(WorkflowError::EmptyNodes);
    }
    validate_resource_contract(parts)?;
    validate_entry(parts.entry, parts.nodes.len())?;
    validate_expressions(&parts.expressions, parts.accessors.len())?;
    validate_accessors(&parts.accessors, parts.slot_count)?;
    let first_start = first_concurrent_start(parts);
    for (index, node) in parts.nodes.iter().enumerate() {
        validate_node_id(node, index)?;
        validate_node(node, parts, first_start)?;
    }
    validate_accessor_paths(&parts.accessors, parts.symbols_count)?;
    validate_constants_symbols(&parts.constants, parts.symbols_count)?;
    validate_build_object_symbols(&parts.nodes, parts.symbols_count)?;
    validate_reachability(parts)?;
    validate_forward_edges(parts)?;
    repeat_counter_ownership::validate(parts)?;
    crate::engine::validate::validate_no_nested_together(parts)?;
    super::concurrent_together_policy::validate(parts)?;
    Ok(())
}

pub(super) fn validate_input_slots(parts: &WorkflowParts) -> Result<(), WorkflowError> {
    let slot_count = parts.slot_count;
    let mut prev_slot: Option<SlotIdx> = None;
    for input_slot in parts.input_slots.as_ref() {
        let current = input_slot.slot;
        let current_value = current.get();
        if current_value >= slot_count {
            return Err(WorkflowError::InputSlotOutOfBounds {
                slot: current,
                kind: input_slot.kind,
            });
        }
        if let Some(prev) = prev_slot {
            let prev_value = prev.get();
            if current_value == prev_value {
                return Err(WorkflowError::DuplicateInputSlot {
                    slot: current,
                    kind: input_slot.kind,
                });
            }
            if current_value < prev_value {
                return Err(WorkflowError::NonCanonicalInputSlotOrder {
                    prev_slot: prev,
                    curr_slot: current,
                });
            }
        }
        super::input_constraints::validate(parts, current, input_slot.kind, &input_slot.constraint)
            .map_err(|issue| WorkflowError::InconsistentInputConstraint {
                slot: current,
                issue,
            })?;
        prev_slot = Some(current);
    }
    Ok(())
}

pub(super) fn validate_input_constraint(
    slot: SlotIdx,
    constraint: &CompiledInputConstraint,
) -> Result<(), WorkflowError> {
    let inconsistent =
        |issue: InputConstraintIssue| WorkflowError::InconsistentInputConstraint { slot, issue };
    if constraint.value_bound().inconsistency() {
        return Err(inconsistent(InputConstraintIssue::MinExceedsMax));
    }
    if constraint.length_bound().inconsistency() {
        return Err(inconsistent(
            InputConstraintIssue::MinLengthExceedsMaxLength,
        ));
    }
    if constraint
        .length_bound()
        .lower()
        .is_some_and(super::input_bounds::negative)
        || constraint
            .length_bound()
            .upper()
            .is_some_and(super::input_bounds::negative)
    {
        return Err(inconsistent(InputConstraintIssue::NegativeLengthBound));
    }
    Ok(())
}

pub(super) fn validate_budget(parts: &WorkflowParts) -> Result<(), WorkflowError> {
    use crate::budget::{BoundednessPolicy, WholeWorkflowBudget};

    let budget = WholeWorkflowBudget::compute(&parts.nodes, parts.entry, &parts.resource_contract)?;

    validate_budget_result(BoundednessPolicy::DEFAULT.validate(&budget))
}

pub(crate) fn validate_budget_result(
    result: Result<(), crate::budget::BudgetError>,
) -> Result<(), WorkflowError> {
    match result {
        Ok(()) => Ok(()),
        Err(error) => Err(WorkflowError::BudgetPolicyExceeded {
            detail: error.dimension(),
        }),
    }
}

pub(crate) fn validate_node_id(node: &CompiledNode, index: usize) -> Result<(), WorkflowError> {
    if node.id.as_usize() == index {
        Ok(())
    } else {
        Err(WorkflowError::NodeIdMismatch {
            expected: StepIdx::new(u16::try_from(index).map_err(|_| {
                WorkflowError::ResourceContractExceeded {
                    resource: ContractResource::Steps,
                }
            })?),
            actual: node.id,
        })
    }
}

pub(crate) fn validate_entry(entry: StepIdx, node_count: usize) -> Result<(), WorkflowError> {
    validate_step(entry, node_count).map_err(|_| WorkflowError::EntryOutOfBounds { entry })
}

fn first_concurrent_start(parts: &WorkflowParts) -> Option<StepIdx> {
    let start = |node: &&CompiledNode| super::concurrent_ownership::is_start(&node.kind);
    parts.nodes.iter().find(start).map(|node| node.id)
}

fn validate_node(
    node: &CompiledNode,
    parts: &WorkflowParts,
    first_start: Option<StepIdx>,
) -> Result<(), WorkflowError> {
    validate_finishability(node)?;
    validate_node_common(node, parts)?;
    if super::concurrent_ownership::is_start(&node.kind) {
        super::concurrent_pair::validate_concurrent_pair(parts, node.id)?;
        super::concurrent_start_entries::validate(parts, node)?;
    }
    if first_start == Some(node.id) {
        super::concurrent_analyze::check_groups(parts, node.id)?;
    }
    if matches!(node.kind, CompiledNodeKind::ConcurrentLaneEnd { .. }) {
        super::concurrent_lane_end::validate(parts, node)?;
    }
    validate_node_kind(&node.kind, parts)?;
    validate_reduce_branch_targets(node)?;
    validate_for_each_next_targets(node)?;
    local_resources::validate(&node.kind, &parts.resource_contract)
}

fn validate_finishability(node: &CompiledNode) -> Result<(), WorkflowError> {
    let missing_output = matches!(
        node.kind,
        CompiledNodeKind::Copy { .. } | CompiledNodeKind::Do { .. }
    ) && node.output.slot().is_none();
    let missing_next = matches!(
        node.kind,
        CompiledNodeKind::Do { .. } | CompiledNodeKind::Nop
    ) && node.routing.next.step().is_none();
    if missing_output || missing_next {
        Err(WorkflowError::UnfinishableNode { step: node.id })
    } else {
        Ok(())
    }
}

fn validate_reduce_branch_targets(node: &CompiledNode) -> Result<(), WorkflowError> {
    match &node.kind {
        CompiledNodeKind::ReduceStart { body, done, .. }
        | CompiledNodeKind::ReduceNext { body, done, .. }
            if !super::target_policy::distinct(body.get(), done.get()) =>
        {
            Err(WorkflowError::ReduceBranchTargetAlias {
                step: node.id,
                target: *body,
            })
        }
        _ => Ok(()),
    }
}

fn validate_for_each_next_targets(node: &CompiledNode) -> Result<(), WorkflowError> {
    match &node.kind {
        CompiledNodeKind::ForEachNext { body, done, .. }
            if !super::target_policy::distinct(body.get(), done.get()) =>
        {
            Err(WorkflowError::ForEachBranchTargetAlias {
                step: node.id,
                target: *body,
            })
        }
        _ => Ok(()),
    }
}

pub(super) fn validate_node_common(
    node: &CompiledNode,
    parts: &WorkflowParts,
) -> Result<(), WorkflowError> {
    validate_optional_slot(node.output.slot(), parts.slot_count)?;
    validate_optional_step(node.routing.next.step(), parts.nodes.len())?;
    validate_optional_step(node.routing.error.handler(), parts.nodes.len())?;
    validate_optional_slot(node.routing.error.error_slot(), parts.slot_count)
}

#[cfg(test)]
#[path = "concurrent/old_analysis_tests/mod.rs"]
mod old_analysis;

#[cfg(any(test, kani))]
mod index_contract;
