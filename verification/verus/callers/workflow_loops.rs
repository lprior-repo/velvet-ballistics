const CALLS: [&str; 5] = ["loop_policy::paired", "loop_policy::enters", "loop_policy::exits", "loop_policy::supported", "loop_policy::owns"];

#[path = "crates/vb_core/src/workflow/repeat_check_validate.rs"]
mod repeat_check_validate {
pub(super) fn validate(
    parts: &WorkflowParts,
    check_index: usize,
    check: &CompiledNode,
    back_target: StepIdx,
) -> Result<(), WorkflowError> {
    let Some((owner_index, owner)) = nearest_active_owner(parts, check_index) else {
        return Err(WorkflowError::BackwardEdge {
            from: check.id,
            to: back_target,
        });
    };
    if !matches!(owner.kind, CompiledNodeKind::RepeatStart { .. }) {
        return Err(WorkflowError::BackwardEdge {
            from: check.id,
            to: back_target,
        });
    }
    let owner_body = match &owner.kind {
        CompiledNodeKind::RepeatStart { body, .. } => *body,
        _ => {
            return Err(WorkflowError::BackwardEdge {
                from: check.id,
                to: back_target,
            });
        }
    };
    let owner_done = match &owner.kind {
        CompiledNodeKind::RepeatStart { done, .. } => *done,
        _ => {
            return Err(WorkflowError::BackwardEdge {
                from: check.id,
                to: back_target,
            });
        }
    };
    let check_attempt = match &check.kind {
        CompiledNodeKind::RepeatCheck { attempt_slot, .. } => *attempt_slot,
        _ => {
            return Err(WorkflowError::BackwardEdge {
                from: check.id,
                to: back_target,
            });
        }
    };
    let check_done = match &check.kind {
        CompiledNodeKind::RepeatCheck { done, .. } => *done,
        _ => {
            return Err(WorkflowError::BackwardEdge {
                from: check.id,
                to: back_target,
            });
        }
    };
    if owner_index >= check_index
        || !super::loop_policy::paired(
            owner.output.slot() == Some(check_attempt),
            owner_body == back_target,
            owner_done == check_done,
            owner_body.as_usize(),
            check_index,
            owner_done.as_usize(),
        )
    {
        return Err(WorkflowError::BackwardEdge {
            from: check.id,
            to: back_target,
        });
    }
    Ok(())
}
}

#[path = "crates/vb_core/src/workflow/repeat_counter_ownership.rs"]
mod repeat_counter_ownership {
fn is_paired_check(
    parts: &WorkflowParts,
    node: &CompiledNode,
    slot: SlotIdx,
    owner: StepIdx,
) -> bool {
    let CompiledNodeKind::RepeatCheck {
        attempt_slot,
        done: check_done,
    } = &node.kind
    else {
        return false;
    };
    let owner_node = parts.nodes.get(owner.as_usize());
    let Some(owner_node) = owner_node else {
        return false;
    };
    let CompiledNodeKind::RepeatStart {
        body,
        done: start_done,
        ..
    } = &owner_node.kind
    else {
        return false;
    };
    super::loop_policy::paired(
        *attempt_slot == slot,
        node.routing.next.step() == Some(*body),
        *check_done == *start_done,
        body.as_usize(),
        node.id.as_usize(),
        start_done.as_usize(),
    )
}
}

#[path = "crates/vb_core/src/workflow/loop_regions/edges.rs"]
mod edges {
fn validate_edge(
    parts: &WorkflowParts,
    region: CompiledLoopRegion,
    regions: &[Option<CompiledLoopRegion>],
    node: &CompiledNode,
    to: StepIdx,
    origin: EdgeOrigin,
) -> Result<(), WorkflowError> {
    let from = node.id;
    let invalid = match (region.contains(from), region.contains(to)) {
        (false, true) => !super::super::loop_policy::enters(
            origin == EdgeOrigin::Kind,
            from == region.start,
            to == region.body,
        ),
        (true, false) => !super::super::loop_policy::exits(
            to == region.done,
            is_finish(parts, to),
            origin == EdgeOrigin::Error,
            to > region.control,
        ),
        (true, true) => {
            super::super::scope_policy::needs_backedge(from.get(), to.get())
                && !owned_backedge(region, regions, node, to, origin)
        }
        (false, false) => false,
    };
    if invalid {
        Err(crossing(region, from, to))
    } else {
        Ok(())
    }
}
fn validate_recovery_support(
    region: CompiledLoopRegion,
    node: &CompiledNode,
) -> Result<(), WorkflowError> {
    if !super::super::loop_policy::supported(
        region.contains(node.id),
        matches!(node.kind, CompiledNodeKind::ErrorHandler { .. }),
    ) {
        return Err(WorkflowError::LoopRegionUnsupported {
            control: region.control,
            step: node.id,
        });
    }
    Ok(())
}
fn owned_backedge(
    outer: CompiledLoopRegion,
    regions: &[Option<CompiledLoopRegion>],
    node: &CompiledNode,
    to: StepIdx,
    origin: EdgeOrigin,
) -> bool {
    let expected = if matches!(node.kind, CompiledNodeKind::RepeatCheck { .. }) {
        EdgeOrigin::Next
    } else {
        EdgeOrigin::Kind
    };
    if origin != expected {
        return false;
    }
    regions
        .get(node.id.as_usize())
        .copied()
        .flatten()
        .is_some_and(|inner| {
            super::super::loop_policy::owns(
                outer.body.get(),
                outer.control.get(),
                inner.body.get(),
                inner.control.get(),
                to.get(),
            )
        })
}
}
