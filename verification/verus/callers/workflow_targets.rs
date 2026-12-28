const CALLS: [&str; 3] = ["target_policy::available", "target_policy::routed", "target_policy::distinct"];

#[path = "crates/vb_core/src/workflow/validate_refs.rs"]
mod validate_refs {
pub(super) fn validate_branch_route(
    branch_count: usize,
    otherwise: Option<StepIdx>,
) -> Result<(), WorkflowError> {
    if !super::target_policy::routed(branch_count, otherwise.is_some()) {
        Err(WorkflowError::EmptyBranchTable)
    } else {
        Ok(())
    }
}
pub(super) fn validate_expr(expr: ExprIdx, expression_count: usize) -> Result<(), WorkflowError> {
    if super::target_policy::available(expr.as_usize(), expression_count) {
        Ok(())
    } else {
        Err(WorkflowError::Expression(CoreError::ExprOutOfBounds {
            expr,
        }))
    }
}
pub(super) fn validate_step(step: StepIdx, node_count: usize) -> Result<(), WorkflowError> {
    if super::target_policy::available(step.as_usize(), node_count) {
        Ok(())
    } else {
        Err(WorkflowError::StepOutOfBounds { step })
    }
}
pub(super) fn validate_slot(slot: SlotIdx, slot_count: u16) -> Result<(), WorkflowError> {
    if super::target_policy::available(slot.as_usize(), usize::from(slot_count)) {
        Ok(())
    } else {
        Err(WorkflowError::SlotOutOfBounds { slot })
    }
}
pub(super) fn validate_const(constant: ConstIdx, const_count: usize) -> Result<(), WorkflowError> {
    if super::target_policy::available(constant.as_usize(), const_count) {
        Ok(())
    } else {
        Err(WorkflowError::ConstOutOfBounds { constant })
    }
}
pub(super) fn validate_accessor(
    accessor: AccessorIdx,
    accessor_count: usize,
) -> Result<(), WorkflowError> {
    if super::target_policy::available(accessor.as_usize(), accessor_count) {
        Ok(())
    } else {
        Err(WorkflowError::Expression(
            CoreError::InvalidCompiledWorkflow {
                reason: "accessor index out of bounds",
            },
        ))
    }
}
}

#[path = "crates/vb_core/src/workflow/validate.rs"]
mod validate {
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
}

#[path = "crates/vb_core/src/workflow/concurrent/pair.rs"]
mod pair {
fn check_continuation(
    parts: &WorkflowParts,
    owner: StepIdx,
    join: StepIdx,
) -> Result<(), WorkflowError> {
    let j = at(parts, join)?;
    if !matches!(j.kind, K::ConcurrentGroupJoin { owner: o } if o == owner) {
        return Err(WorkflowError::LoopRegionUnpaired { control: join });
    }
    let next = j
        .routing
        .next
        .step()
        .ok_or(WorkflowError::LoopRegionUnpaired { control: join })?;
    if !super::target_policy::available(join.as_usize(), next.as_usize()) {
        return Err(WorkflowError::BackwardEdge {
            from: join,
            to: next,
        });
    }
    if !super::target_policy::available(next.as_usize(), parts.nodes.len()) {
        return Err(WorkflowError::StepOutOfBounds { step: next });
    }
    Ok(())
}
fn check_join_direction(owner: StepIdx, join: StepIdx) -> Result<(), WorkflowError> {
    if !super::target_policy::available(owner.as_usize(), join.as_usize()) {
        Err(WorkflowError::BackwardEdge {
            from: owner,
            to: join,
        })
    } else {
        Ok(())
    }
}
}
