const CALLS: [&str; 4] = ["nested_bounds::eligible", "nested_bounds::possible", "nested_bounds::endpoints", "nested_bounds::inner"];

#[path = "crates/vb_core/src/engine/validate/nested_together.rs"]
mod nested_together_pins {
pub fn validate_no_nested_together(parts: &WorkflowParts) -> Result<(), WorkflowError> {
    let together_starts = collect_together_starts(&parts.nodes);
    if !super::nested_bounds::possible(together_starts.len()) {
        return Ok(());
    }
    let together_set = together_starts.iter().copied().collect();
    for node in &parts.nodes {
        if let Some(inner) = find_nested_together_in_node(&parts.nodes, &together_set, node) {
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

fn find_nested_together_in_branch(
    nodes: &[crate::workflow::CompiledNode],
    together_set: &std::collections::BTreeSet<StepIdx>,
    branch_entry: &StepIdx,
    join: StepIdx,
    outer: StepIdx,
) -> Option<StepIdx> {
    let entry_idx = branch_entry.as_usize();
    if !super::nested_bounds::endpoints(entry_idx, join.as_usize(), nodes.len()) {
        return None;
    }
    if walk_contains_together_start(nodes, together_set, entry_idx, join.as_usize(), outer) {
        return Some(find_inner_together_start(
            nodes,
            together_set,
            entry_idx,
            join.as_usize(),
            outer,
        ));
    }
    None
}

fn visit_together_node(
    nodes: &[crate::workflow::CompiledNode],
    together_set: &std::collections::BTreeSet<StepIdx>,
    idx: usize,
    stop_idx: usize,
    outer: StepIdx,
    visited: &mut std::collections::BTreeSet<usize>,
    stack: &mut Vec<usize>,
) -> TogetherWalkVisit {
    if !super::nested_bounds::eligible(idx, stop_idx, nodes.len()) || !visited.insert(idx) {
        return TogetherWalkVisit::Continue;
    }
    let Ok(step_u16) = u16::try_from(idx) else {
        return TogetherWalkVisit::Overflow;
    };
    let step = StepIdx::new(step_u16);
    if super::nested_bounds::inner(step.get(), outer.get(), together_set.contains(&step)) {
        return TogetherWalkVisit::Found(step);
    }
    let Some(node) = nodes.get(idx) else {
        return TogetherWalkVisit::Continue;
    };
    push_nested_group_entries(node, stack);
    TogetherWalkVisit::Continue
}

}
