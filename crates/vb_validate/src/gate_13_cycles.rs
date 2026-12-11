#![forbid(unsafe_code)]
//! Gate 13: No circular references in slot dependency graph.

use crate::{ValidationError, ValidationResult};
use vb_core::ids::{ExprIdx, SlotIdx};
use vb_core::workflow::{
    AccessorProgram, CompiledNode, CompiledNodeKind, ExprOp, ExprProgram, WorkflowParts,
};

pub(crate) fn validate_gate_13_no_slot_cycles(parts: &WorkflowParts) -> ValidationResult<()> {
    // Executable flow, including the first activation, proves initialized cycles.
    // The legacy graph retains cycle diagnostics when that proof fails; Gate 14
    // independently reports every assignment or type failure.
    match vb_core::workflow::validate_slot_flow(parts) {
        Ok(()) => Ok(()),
        Err(error) if error.reason == vb_core::workflow::SlotFlowFailure::AnalysisCapacity => {
            Err(ValidationError::TypeMismatch {
                expected: "bounded compiled slot flow".into(),
                found: error.to_string(),
            })
        }
        Err(_) => validate_dependency_graph(parts),
    }
}

fn validate_dependency_graph(parts: &WorkflowParts) -> ValidationResult<()> {
    let slot_count = usize::from(parts.slot_count);
    if slot_count == 0 {
        return Ok(());
    }

    let mut adjacency: Vec<Vec<usize>> = vec![Vec::new(); slot_count];

    for node in parts.nodes.iter() {
        let reads = node_reads(node, &parts.nodes, &parts.expressions, &parts.accessors);
        if let Some(output) = node.output.slot() {
            for read_slot in reads {
                add_dependency(&mut adjacency, slot_count, output, read_slot);
            }
        }
        if let CompiledNodeKind::ForEachStart {
            input, item_slot, ..
        }
        | CompiledNodeKind::ForEachConcurrentStart {
            input, item_slot, ..
        } = &node.kind
        {
            add_dependency(&mut adjacency, slot_count, *item_slot, *input);
        }
    }

    let mut visited: Vec<u8> = vec![0; slot_count];
    for slot in 0..slot_count {
        if visited.get(slot) == Some(&0) {
            detect_cycle_dfs(slot, &adjacency, &mut visited)?;
        }
    }
    Ok(())
}

fn add_dependency(
    adjacency: &mut [Vec<usize>],
    slot_count: usize,
    writer: SlotIdx,
    reader: SlotIdx,
) {
    let out_usize = writer.as_usize();
    let read_usize = reader.as_usize();
    if out_usize < slot_count
        && read_usize < slot_count
        && read_usize != out_usize
        && let Some(list) = adjacency.get_mut(out_usize)
        && !list.contains(&read_usize)
    {
        list.push(read_usize);
    }
}

fn detect_cycle_dfs(
    start: usize,
    adjacency: &[Vec<usize>],
    visited: &mut [u8],
) -> ValidationResult<()> {
    let mut stack: Vec<(usize, usize)> = vec![(start, 0)];
    if let Some(state) = visited.get_mut(start) {
        *state = 1;
    }
    while let Some((slot, next_idx)) = stack.pop() {
        let neighbors: &[usize] = adjacency.get(slot).map_or(&[], Vec::as_slice);
        if let Some(&neighbor) = neighbors.get(next_idx) {
            stack.push((slot, next_idx.saturating_add(1)));
            let color =
                visited
                    .get(neighbor)
                    .copied()
                    .ok_or(ValidationError::SlotDependencyCycle {
                        slot,
                        chain: format!("slot {slot} -> slot {neighbor}"),
                    })?;
            if color == 1 {
                return Err(ValidationError::SlotDependencyCycle {
                    slot,
                    chain: format!("slot {slot} -> slot {neighbor}"),
                });
            }
            if color == 0 {
                if let Some(state) = visited.get_mut(neighbor) {
                    *state = 1;
                }
                stack.push((neighbor, 0));
            }
        } else if let Some(state) = visited.get_mut(slot) {
            *state = 2;
        }
    }
    Ok(())
}

fn collect_expr_reads(
    expr: ExprIdx,
    expressions: &[ExprProgram],
    accessors: &[AccessorProgram],
    reads: &mut Vec<SlotIdx>,
) {
    if let Some(ep) = expressions.get(expr.as_usize()) {
        for op in ep.ops.iter() {
            match op {
                ExprOp::LoadSlot(s) => reads.push(*s),
                ExprOp::LoadAccessor(acc_idx) => {
                    if let Some(accessor) = accessors.get(acc_idx.as_usize()) {
                        reads.push(accessor.root);
                    }
                }
                _ => {}
            }
        }
    }
}

fn node_reads(
    node: &CompiledNode,
    nodes: &[CompiledNode],
    expressions: &[ExprProgram],
    accessors: &[AccessorProgram],
) -> Vec<SlotIdx> {
    let mut reads = Vec::new();
    match &node.kind {
        CompiledNodeKind::Nop | CompiledNodeKind::SetConst { .. } => {}
        CompiledNodeKind::Copy { source } => {
            reads.push(*source);
        }
        CompiledNodeKind::EvalExpr { expr } => {
            collect_expr_reads(*expr, expressions, accessors, &mut reads);
        }
        CompiledNodeKind::BuildObject { fields } => {
            for (_, s) in fields.iter() {
                reads.push(*s);
            }
        }
        CompiledNodeKind::BuildList { items } => {
            for s in items.iter() {
                reads.push(*s);
            }
        }
        CompiledNodeKind::Do { input, .. } => {
            reads.push(*input);
        }
        CompiledNodeKind::Choose { branches, .. } => {
            for b in branches.iter() {
                collect_expr_reads(b.condition, expressions, accessors, &mut reads);
            }
        }
        CompiledNodeKind::ChooseSlot { branches, .. } => {
            for b in branches.iter() {
                reads.push(b.condition);
            }
        }
        CompiledNodeKind::ForEachStart { input, .. }
        | CompiledNodeKind::ForEachConcurrentStart { input, .. } => {
            reads.push(*input);
        }
        CompiledNodeKind::ForEachNext { iterator_slot, .. } => {
            reads.push(*iterator_slot);
        }
        CompiledNodeKind::ForEachJoin { .. } => {}
        CompiledNodeKind::TogetherStart { .. }
        | CompiledNodeKind::TogetherConcurrentStart { .. }
        | CompiledNodeKind::FirstSuccessStart { .. } => {}
        CompiledNodeKind::TogetherBranch { accumulator, .. } => {
            reads.push(*accumulator);
        }
        CompiledNodeKind::TogetherJoin { accumulator, .. } => {
            reads.push(*accumulator);
        }
        CompiledNodeKind::CollectStart { source, .. } => {
            reads.push(*source);
        }
        CompiledNodeKind::CollectPage { collector_slot, .. } => {
            reads.push(*collector_slot);
        }
        CompiledNodeKind::CollectNext { collector_slot, .. } => {
            reads.push(*collector_slot);
        }
        CompiledNodeKind::CollectFinish { collector_slot } => {
            reads.push(*collector_slot);
        }
        CompiledNodeKind::ReduceStart {
            input, accumulator, ..
        } => {
            reads.push(*input);
            reads.push(*accumulator);
        }
        CompiledNodeKind::ReduceNext {
            iterator_slot,
            accumulator,
            ..
        } => {
            reads.push(*iterator_slot);
            reads.push(*accumulator);
        }
        CompiledNodeKind::ReduceFinish { accumulator } => {
            reads.push(*accumulator);
        }
        CompiledNodeKind::RepeatStart { .. } => {}
        CompiledNodeKind::RepeatAttempt { .. } => {}
        CompiledNodeKind::RepeatCheck { attempt_slot, .. } => {
            reads.push(*attempt_slot);
        }
        CompiledNodeKind::RepeatFinish { result } => {
            reads.push(*result);
        }
        CompiledNodeKind::WaitUntil { deadline_slot } => {
            reads.push(*deadline_slot);
        }
        CompiledNodeKind::WaitEvent {
            event,
            timeout_slot,
        } => {
            reads.push(*event);
            if let Some(t) = timeout_slot.slot() {
                reads.push(t);
            }
        }
        CompiledNodeKind::Ask {
            prompt,
            timeout_slot,
        } => {
            reads.push(*prompt);
            if let Some(t) = timeout_slot.slot() {
                reads.push(t);
            }
        }
        CompiledNodeKind::AskResume { answer } => {
            reads.push(*answer);
        }
        CompiledNodeKind::RetryCheck { policy_slot, .. } => {
            reads.push(*policy_slot);
        }
        CompiledNodeKind::ErrorHandler { .. } | CompiledNodeKind::Jump { .. } => {}
        CompiledNodeKind::Finish { result } => {
            reads.push(*result);
        }
        CompiledNodeKind::ConcurrentLaneEnd {
            result: Some(result),
            ..
        } => {
            reads.push(*result);
        }
        CompiledNodeKind::ConcurrentGroupJoin { owner } => {
            for candidate in nodes {
                if let CompiledNodeKind::ConcurrentLaneEnd {
                    owner: lane_owner,
                    result: Some(result),
                } = &candidate.kind
                    && lane_owner == owner
                {
                    reads.push(*result);
                }
            }
        }
        _ => {}
    }
    reads
}

#[cfg(test)]
#[path = "gate_13_cycles/tests.rs"]
mod tests;
