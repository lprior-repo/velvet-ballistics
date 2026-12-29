use crate::ids::StepIdx;
use crate::workflow::{CompiledNode, CompiledNodeKind};
use std::collections::{HashMap, HashSet};

use super::loop_body::visit_node_for_total_steps;
use super::successors::remove_tracked_step;
use super::{BudgetTraversalError, find_node_position};

struct Frame {
    entry: StepIdx,
    // A choice suspends before it is visited. Reserve only the positions
    // actually reached in this frame, not an entire graph per pending arm.
    visited: HashSet<usize>,
    visit_limit: usize,
    stack: Vec<StepIdx>,
    jump_edges: Vec<(u16, u16)>,
    in_path: Vec<u16>,
    total: u64,
}

impl Frame {
    fn new(entry: StepIdx, node_count: usize) -> Self {
        Self {
            entry,
            visited: HashSet::new(),
            visit_limit: node_count,
            stack: vec![entry],
            jump_edges: Vec::new(),
            in_path: Vec::new(),
            total: 0,
        }
    }

    fn pending_target(
        &self,
        nodes: &[CompiledNode],
        current: StepIdx,
        position: usize,
        cache: &HashMap<StepIdx, u64>,
    ) -> Result<Option<StepIdx>, BudgetTraversalError> {
        if self.visited.contains(&position) {
            return Ok(None);
        }
        let node = nodes
            .get(position)
            .ok_or(BudgetTraversalError::StepOutOfBounds { step: current })?;
        match &node.kind {
            CompiledNodeKind::Choose {
                branches,
                otherwise,
            } => Ok(otherwise
                .step()
                .iter()
                .copied()
                .chain(branches.iter().map(|branch| branch.target))
                .find(|target| !cache.contains_key(target))),
            CompiledNodeKind::ChooseSlot {
                branches,
                otherwise,
            } => Ok(otherwise
                .step()
                .iter()
                .copied()
                .chain(branches.iter().map(|branch| branch.target))
                .find(|target| !cache.contains_key(target))),
            _ => Ok(None),
        }
    }

    fn visit(
        &mut self,
        nodes: &[CompiledNode],
        current: StepIdx,
        position: usize,
        cache: &HashMap<StepIdx, u64>,
    ) -> Result<(), BudgetTraversalError> {
        remove_tracked_step(&mut self.in_path, current.get());
        if position >= self.visit_limit {
            return Err(BudgetTraversalError::StepOutOfBounds { step: current });
        }
        if !self.visited.insert(position) {
            return Ok(());
        }
        self.total = visit_node_for_total_steps(
            nodes,
            current,
            nodes.len(),
            position,
            &mut self.jump_edges,
            &mut self.in_path,
            self.total,
            &mut self.stack,
            cache,
        )?;
        Ok(())
    }
}
pub(super) fn count(
    nodes: &[CompiledNode],
    entry: StepIdx,
    node_count: usize,
) -> Result<u64, BudgetTraversalError> {
    let mut frames = Vec::new();
    frames.push(Frame::new(entry, node_count));
    let mut cache = HashMap::new();
    let mut active = HashSet::from([entry]);

    loop {
        let Some(mut frame) = frames.pop() else {
            return Err(BudgetTraversalError::StepOutOfBounds { step: entry });
        };

        if let Some(current) = frame.stack.pop() {
            let position = find_node_position(nodes, current, nodes.len())?;
            let target = frame.pending_target(nodes, current, position, &cache)?;
            if let Some(target) = target {
                if !active.insert(target) {
                    return Err(BudgetTraversalError::JumpCycle {
                        step: current,
                        target,
                    });
                }
                frame.stack.push(current);
                frames.push(frame);
                frames.push(Frame::new(target, node_count));
            } else {
                frame.visit(nodes, current, position, &cache)?;
                frames.push(frame);
            }
        } else {
            if frames.is_empty() {
                return Ok(frame.total);
            }
            active.remove(&frame.entry);
            let _previous = cache.insert(frame.entry, frame.total);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{ExprIdx, SlotIdx};
    use crate::workflow::{ExprBranch, SlotBranch, node};

    fn chain(depth: u16, tail: CompiledNodeKind) -> Vec<CompiledNode> {
        let mut nodes = Vec::new();
        for id in 0..depth {
            let target = StepIdx::new(id.strict_add(1));
            let kind = if id % 2 == 0 {
                CompiledNodeKind::Choose {
                    branches: vec![ExprBranch {
                        condition: ExprIdx::new(0),
                        target,
                    }]
                    .into_boxed_slice(),
                    otherwise: Some(target).into(),
                }
            } else {
                CompiledNodeKind::ChooseSlot {
                    branches: vec![SlotBranch {
                        condition: SlotIdx::new(0),
                        target,
                    }]
                    .into_boxed_slice(),
                    otherwise: Some(target).into(),
                }
            };
            nodes.push(node(StepIdx::new(id), kind, None, None));
        }
        nodes.push(node(StepIdx::new(depth), tail, None, None));
        nodes
    }

    #[test]
    fn nested_choose_chain_has_linear_pending_visit_capacity() {
        for depth in [1024, 2048, 4096] {
            let nodes = chain(
                depth,
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(0),
                },
            );
            assert_eq!(
                count(&nodes, StepIdx::ZERO, nodes.len()),
                Ok(u64::from(depth) + 1)
            );
            // Each choice suspends before its first visit. Sum the actual reserved
            // capacities, not resident pages (zero-filled pages may be lazy).
            let reserved: usize = nodes
                .iter()
                .map(|node| Frame::new(node.id, nodes.len()).visited.capacity())
                .sum();
            assert!(
                reserved <= nodes.len(),
                "{} nodes reserved {reserved} visits",
                nodes.len()
            );
        }
    }

    #[test]
    fn shared_tail_counts_in_each_arm_and_preserves_visit_limit() {
        let nodes = [
            node(
                StepIdx::ZERO,
                CompiledNodeKind::Choose {
                    branches: vec![ExprBranch {
                        condition: ExprIdx::new(0),
                        target: StepIdx::new(1),
                    }]
                    .into_boxed_slice(),
                    otherwise: Some(StepIdx::new(2)).into(),
                },
                None,
                None,
            ),
            node(
                StepIdx::new(1),
                CompiledNodeKind::Nop,
                None,
                Some(StepIdx::new(2)),
            ),
            node(
                StepIdx::new(2),
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(0),
                },
                None,
                None,
            ),
        ];
        // The shorter otherwise arm is cached first. It must not mark the
        // common finish as visited in the longer arm.
        assert_eq!(count(&nodes, StepIdx::ZERO, nodes.len()), Ok(3));
        assert_eq!(
            count(&nodes, StepIdx::ZERO, 2),
            Err(BudgetTraversalError::StepOutOfBounds {
                step: StepIdx::new(2)
            })
        );
    }

    #[test]
    fn nested_choose_back_edge_reports_exact_active_ancestor() {
        let target = StepIdx::new(11);
        let nodes = chain(
            100,
            CompiledNodeKind::Choose {
                branches: vec![ExprBranch {
                    condition: ExprIdx::new(0),
                    target,
                }]
                .into_boxed_slice(),
                otherwise: None.into(),
            },
        );
        assert_eq!(
            count(&nodes, StepIdx::ZERO, nodes.len()),
            Err(BudgetTraversalError::JumpCycle {
                step: StepIdx::new(100),
                target
            })
        );
    }
}
