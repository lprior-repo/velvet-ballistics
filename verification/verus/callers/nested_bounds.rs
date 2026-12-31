const CALLS: [&str; 4] = ["nested_bounds::eligible", "nested_bounds::possible", "nested_bounds::endpoints", "nested_bounds::inner"];

#[path = "crates/vb_core/src/engine/validate/nested_together.rs"]
mod nested_together_pins {
// VB-218: use the same WorkflowParts and node count in both depth-first
// walks. The join and outer owner remain excluded. The proof is over the
// resulting visit order, not an assumption of numerically ordered steps.
pub fn validate_no_nested_together(parts: &WorkflowParts) -> Result<(), WorkflowError> {
    let together_starts = collect_together_starts(&parts.nodes);
    if !super::nested_bounds::possible(together_starts.len()) {
        return Ok(());
    }
    let together_set = together_starts.iter().copied().collect();
    for node in &parts.nodes {
        if let Some(inner) = find_nested_together_in_node(parts, &together_set, node) {
            return Err(WorkflowError::NestedTogether {
                outer: node.id,
                inner,
            });
        }
    }
    Ok(())
}

fn collect_together_starts(nodes: &[crate::workflow::CompiledNode]) -> Vec<StepIdx> {
    nodes
        .iter()
        .filter_map(|node| match &node.kind {
            CompiledNodeKind::TogetherStart { .. }
            | CompiledNodeKind::TogetherConcurrentStart { .. } => Some(node.id),
            _ => None,
        })
        .collect()
}

fn find_nested_together_in_node(
    parts: &WorkflowParts,
    together_set: &std::collections::BTreeSet<StepIdx>,
    node: &crate::workflow::CompiledNode,
) -> Option<StepIdx> {
    let (branches, join) = match &node.kind {
        CompiledNodeKind::TogetherStart { branches, join }
        | CompiledNodeKind::TogetherConcurrentStart { branches, join } => (branches, *join),
        _ => return None,
    };
    for branch_entry in branches {
        if let Some(inner) =
            find_nested_together_in_branch(parts, together_set, branch_entry, join, node.id)
        {
            return Some(inner);
        }
    }
    None
}

fn find_nested_together_in_branch(
    parts: &WorkflowParts,
    together_set: &std::collections::BTreeSet<StepIdx>,
    branch_entry: &StepIdx,
    join: StepIdx,
    outer: StepIdx,
) -> Option<StepIdx> {
    let entry_idx = branch_entry.as_usize();
    if !super::nested_bounds::endpoints(entry_idx, join.as_usize(), parts.nodes.len()) {
        return None;
    }
    if walk_contains_together_start(parts, together_set, entry_idx, join.as_usize(), outer) {
        return Some(find_inner_together_start(
            parts,
            together_set,
            entry_idx,
            join.as_usize(),
            outer,
        ));
    }
    None
}

fn walk_contains_together_start(
    parts: &WorkflowParts,
    together_set: &std::collections::BTreeSet<StepIdx>,
    start_idx: usize,
    stop_idx: usize,
    outer: StepIdx,
) -> bool {
    let mut visited: std::collections::BTreeSet<usize> = std::collections::BTreeSet::new();
    let mut stack: Vec<usize> = vec![start_idx];
    while let Some(idx) = stack.pop() {
        match visit_together_node(
            parts,
            together_set,
            idx,
            stop_idx,
            outer,
            &mut visited,
            &mut stack,
        ) {
            TogetherWalkVisit::Found(_) => return true,
            TogetherWalkVisit::Continue | TogetherWalkVisit::Overflow => {}
        }
    }
    false
}

fn find_inner_together_start(
    parts: &WorkflowParts,
    together_set: &std::collections::BTreeSet<StepIdx>,
    start_idx: usize,
    stop_idx: usize,
    outer: StepIdx,
) -> StepIdx {
    let mut visited: std::collections::BTreeSet<usize> = std::collections::BTreeSet::new();
    let mut stack: Vec<usize> = vec![start_idx];
    while let Some(idx) = stack.pop() {
        match visit_together_node(
            parts,
            together_set,
            idx,
            stop_idx,
            outer,
            &mut visited,
            &mut stack,
        ) {
            TogetherWalkVisit::Found(step) => return step,
            TogetherWalkVisit::Overflow => return outer,
            TogetherWalkVisit::Continue => {}
        }
    }
    outer
}

fn visit_together_node(
    parts: &WorkflowParts,
    together_set: &std::collections::BTreeSet<StepIdx>,
    idx: usize,
    stop_idx: usize,
    outer: StepIdx,
    visited: &mut std::collections::BTreeSet<usize>,
    stack: &mut Vec<usize>,
) -> TogetherWalkVisit {
    if !super::nested_bounds::eligible(idx, stop_idx, parts.nodes.len()) || !visited.insert(idx) {
        return TogetherWalkVisit::Continue;
    }
    let Ok(step_u16) = u16::try_from(idx) else {
        return TogetherWalkVisit::Overflow;
    };
    let step = StepIdx::new(step_u16);
    if super::nested_bounds::inner(step.get(), outer.get(), together_set.contains(&step)) {
        return TogetherWalkVisit::Found(step);
    }
    stack.extend(branch_successors(parts, step, stop_idx));
    TogetherWalkVisit::Continue
}

fn branch_successors(
    parts: &WorkflowParts,
    step: StepIdx,
    join: usize,
) -> impl Iterator<Item = usize> {
    // An error handler beyond the join runs after this group releases its reservation.
    let handler = parts
        .nodes
        .get(step.as_usize())
        .and_then(|node| node.routing.error.handler());
    control_successors_parts(parts, step)
        .into_iter()
        .filter(move |target| Some(*target) != handler || target.as_usize() < join)
        .map(|target| target.as_usize())
}

}

// The shared successor walk adds error routes and concurrent lane re-entry
// to ordinary continuation and kind-specific targets. Pin the delegation
// as well as the guard calls. Target enumeration itself is not proved here.
#[path = "crates/vb_core/src/workflow/plan_successors.rs"]
mod successor_pins {
#[must_use]
pub fn control_successors_parts(parts: &super::WorkflowParts, step: StepIdx) -> Vec<StepIdx> {
    let mut targets = Vec::new();
    let Some(node) = parts.nodes.get(step.as_usize()) else {
        return targets;
    };
    push_node_successors(node, &mut targets);
    if let CompiledNodeKind::ConcurrentLaneEnd { owner, .. } = &node.kind
        && let Some(owner_node) = parts.nodes.get(owner.as_usize())
    {
        push_node_successors(owner_node, &mut targets);
    }
    targets
}

fn push_node_successors(node: &CompiledNode, targets: &mut Vec<StepIdx>) {
    targets.extend(node.routing.next.step());
    targets.extend(node.routing.error.handler());
    collect_node_targets(&node.kind, targets);
}
}
