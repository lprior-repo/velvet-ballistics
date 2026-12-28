const CALLS: [&str; 6] = ["lane_bounds::end", "lane_bounds::forward", "lane_bounds::inside", "lane_bounds::nonempty", "lane_bounds::ordinary", "lane_bounds::stops"];

#[path = "crates/vb_core/src/budget/concurrent/header.rs"]
mod pin_header {
fn validate_join(
    nodes: &[CompiledNode],
    node: &CompiledNode,
    join: StepIdx,
) -> Result<(), BudgetTraversalError> {
    if !lane_bounds::forward(node.id.as_usize(), join.as_usize()) {
        return Err(BudgetTraversalError::BackwardScopeExit {
            from: node.id,
            to: join,
        });
    }
    let j = node_at(nodes, join)?;
    if !matches!(j.kind, K::ConcurrentGroupJoin { owner } if owner == node.id) {
        return Err(BudgetTraversalError::BackwardScopeExit {
            from: node.id,
            to: join,
        });
    }
    Ok(())
}

fn validate_entries(
    nodes: &[CompiledNode],
    node: &CompiledNode,
    branches: &[StepIdx],
    join: StepIdx,
) -> Result<(), BudgetTraversalError> {
    for b in branches {
        if !lane_bounds::inside(node.id.as_usize(), b.as_usize(), join.as_usize()) {
            return Err(BudgetTraversalError::BackwardScopeExit {
                from: node.id,
                to: *b,
            });
        }
        node_at(nodes, *b)?;
    }
    Ok(())
}

fn validate_new_start(
    nodes: &[CompiledNode],
    node: &CompiledNode,
) -> Result<(), BudgetTraversalError> {
    let (branches, join, at_once) = match node.kind {
        K::ForEachConcurrentStart {
            body,
            join,
            at_once,
            ..
        } => (vec![body], join, Some(at_once)),
        K::TogetherConcurrentStart {
            ref branches, join, ..
        }
        | K::FirstSuccessStart {
            ref branches, join, ..
        } => (branches.to_vec(), join, None),
        _ => return Ok(()),
    };
    if !lane_bounds::nonempty(branches.len()) {
        return Err(BudgetTraversalError::StepOutOfBounds { step: node.id });
    }
    validate_join(nodes, node, join)?;
    if let Some(n) = at_once
        && !lane_bounds::nonempty(usize::from(n.get()))
    {
        return Err(BudgetTraversalError::StepOutOfBounds { step: node.id });
    }
    validate_entries(nodes, node, &branches, join)
}
}

#[path = "crates/vb_core/src/budget/concurrent/edges.rs"]
mod pin_edges {
fn should_queue_error(boundary: Boundary, handler: StepIdx) -> bool {
    if let Boundary::Loop { done, .. } = boundary {
        !lane_bounds::forward(handler.as_usize(), done.as_usize())
    } else {
        false
    }
}

fn normal_targets(
    nodes: &[CompiledNode],
    node: &CompiledNode,
    boundary: Boundary,
) -> Result<Vec<StepIdx>, BudgetTraversalError> {
    if legacy::valid_latch(nodes, node, boundary)? {
        return Ok(Vec::new());
    }
    match node.kind {
        K::ForEachConcurrentStart { join, .. }
        | K::TogetherConcurrentStart { join, .. }
        | K::FirstSuccessStart { join, .. }
        | K::TogetherStart { join, .. } => Ok(vec![join]),
        K::ForEachStart { body, done, .. }
        | K::CollectStart { body, done, .. }
        | K::ReduceStart { body, done, .. }
        | K::RepeatStart { body, done, .. } => {
            let mut out = vec![done];
            crate::budget::loop_region::push_body_error_exits(nodes, body, done, &mut out);
            Ok(out)
        }
        K::Choose { .. } | K::ChooseSlot { .. } => Ok(Vec::new()),
        K::ConcurrentLaneEnd { owner, .. } => lane_end(node, boundary, owner),
        K::Finish { .. } => terminal(nodes, node, boundary),
        _ => ordinary_checked(nodes, node, boundary),
    }
}

fn lane_end(
    node: &CompiledNode,
    boundary: Boundary,
    owner: StepIdx,
) -> Result<Vec<StepIdx>, BudgetTraversalError> {
    if let Boundary::Lane {
        owner: expected,
        join,
    } = boundary
        && lane_bounds::end(
            owner == expected,
            node.routing.next.step().is_none_or(|next| next == join),
        )
    {
        return Ok(Vec::new());
    }
    Err(BudgetTraversalError::StepOutOfBounds { step: node.id })
}

fn new_lane(nodes: &[CompiledNode], boundary: Boundary) -> Result<bool, BudgetTraversalError> {
    let Boundary::Lane { owner, .. } = boundary else {
        return Ok(false);
    };
    Ok(!matches!(
        node_at(nodes, owner)?.kind,
        K::TogetherStart { .. }
    ))
}

fn terminal(
    nodes: &[CompiledNode],
    node: &CompiledNode,
    boundary: Boundary,
) -> Result<Vec<StepIdx>, BudgetTraversalError> {
    if new_lane(nodes, boundary)? {
        return Err(BudgetTraversalError::StepOutOfBounds { step: node.id });
    }
    Ok(Vec::new())
}

fn ordinary_checked(
    nodes: &[CompiledNode],
    node: &CompiledNode,
    boundary: Boundary,
) -> Result<Vec<StepIdx>, BudgetTraversalError> {
    let out = ordinary_targets(node)?;
    if !lane_bounds::ordinary(
        new_lane(nodes, boundary)?,
        out.is_empty(),
        out.iter().any(|step| boundary.stops(*step)),
    ) {
        return Err(BudgetTraversalError::StepOutOfBounds { step: node.id });
    }
    Ok(out)
}

pub(super) fn targets(
    nodes: &[CompiledNode],
    node: &CompiledNode,
    boundary: Boundary,
) -> Result<Vec<StepIdx>, BudgetTraversalError> {
    let mut out = normal_targets(nodes, node, boundary)?;
    if let Some(h) = node.routing.error.handler()
        && !should_queue_error(boundary, h)
    {
        out.push(h);
    }
    Ok(out)
}
}

#[path = "crates/vb_core/src/budget/concurrent/scope.rs"]
mod pin_scope {
impl Boundary {
    pub(super) fn stops(&self, step: StepIdx) -> bool {
        match *self {
            Boundary::Lane { join, .. } => {
                super::lane_bounds::stops(step.as_usize(), join.as_usize())
            }
            Boundary::Loop { done, .. } => {
                super::lane_bounds::stops(step.as_usize(), done.as_usize())
            }
            Boundary::Run => false,
        }
    }
}

pub(super) fn targets(
    nodes: &[CompiledNode],
    node: &CompiledNode,
    boundary: Boundary,
) -> Result<Vec<StepIdx>, BudgetTraversalError> {
    edges::targets(nodes, node, boundary)
}

pub(super) fn stops(
    nodes: &[CompiledNode],
    boundary: Boundary,
    step: StepIdx,
) -> Result<bool, BudgetTraversalError> {
    if !boundary.stops(step) {
        return Ok(false);
    }
    if let Boundary::Lane { owner, .. } = boundary
        && !matches!(
            node_at(nodes, owner)?.kind,
            crate::workflow::CompiledNodeKind::TogetherStart { .. }
        )
    {
        return Err(BudgetTraversalError::StepOutOfBounds { step });
    }
    Ok(true)
}
}

#[path = "crates/vb_core/src/budget/concurrent/legacy.rs"]
mod pin_legacy {
pub(super) fn valid_latch(
    nodes: &[CompiledNode],
    node: &CompiledNode,
    boundary: Boundary,
) -> Result<bool, BudgetTraversalError> {
    let Boundary::Loop {
        owner, body, done, ..
    } = boundary
    else {
        return Ok(false);
    };
    let shape = match control_shape(node) {
        Some(s) => s,
        None => return Ok(false),
    };
    if shape.body != body || shape.done != done {
        return Ok(false);
    }
    Ok(start_shape(node_at(nodes, owner)?) == Some(shape)
        && node.id >= body
        && lane_bounds::forward(node.id.as_usize(), done.as_usize()))
}
}
