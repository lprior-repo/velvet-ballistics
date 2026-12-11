//! Possibly-skipped output audit.
//!
//! Conservative any-read rejection: slots produced by conditional `do` steps
//! are flagged if any emitted read references them, including reads that
//! appear before the producer in source order. This does not infer a
//! guaranteed execution path, nor does it permit reads under the same guard.

#![forbid(unsafe_code)]

use std::collections::HashSet;

use crate::{CompileError, StepPrimitive, WorkflowSource};
use vb_core::{CompiledNode, CompiledNodeKind, ExprOp, SlotIdx};

use super::SlotCompiler;
use super::part_11::slot_idx_for_step;

pub(super) struct PossiblySkippedOutputs {
    slots: HashSet<SlotIdx>,
}

impl PossiblySkippedOutputs {
    pub(super) fn from_source(source: &WorkflowSource) -> Result<Self, CompileError> {
        let mut slots = HashSet::new();
        for (i, step) in source.steps().iter().enumerate() {
            if step.condition.is_some() && matches!(step.primitive, StepPrimitive::Do { .. }) {
                let idx = slot_idx_for_step(i)?;
                slots.insert(idx);
            }
        }
        if !slots.is_empty() && source.result().is_none() {
            match source.steps().last() {
                Some(last) if matches!(last.primitive, StepPrimitive::Finish { .. }) => {}
                _ => return Err(CompileError::LastStepMustFinish),
            }
        }
        Ok(Self { slots })
    }

    pub(super) fn validate(&self, builder: &SlotCompiler) -> Result<(), CompileError> {
        if self.slots.is_empty() {
            return Ok(());
        }
        for node in builder.nodes.iter() {
            self.check_node(node)?;
        }
        for expr in builder.expressions.iter() {
            for op in expr.ops.iter() {
                if let ExprOp::LoadSlot(slot) = op {
                    self.check(*slot, "expression")?;
                }
            }
        }
        for accessor in builder.accessors.iter() {
            self.check(accessor.root, "accessor.root")?;
        }
        Ok(())
    }

    fn check(&self, slot: SlotIdx, consumer: &'static str) -> Result<(), CompileError> {
        if self.slots.contains(&slot) {
            return Err(CompileError::PossiblySkippedReference { slot, consumer });
        }
        Ok(())
    }

    fn check_node(&self, node: &CompiledNode) -> Result<(), CompileError> {
        match &node.kind {
            CompiledNodeKind::Nop
            | CompiledNodeKind::SetConst { .. }
            | CompiledNodeKind::EvalExpr { .. }
            | CompiledNodeKind::Choose { .. }
            | CompiledNodeKind::TogetherStart { .. }
            | CompiledNodeKind::TogetherConcurrentStart { .. }
            | CompiledNodeKind::FirstSuccessStart { .. }
            | CompiledNodeKind::ConcurrentGroupJoin { .. }
            | CompiledNodeKind::RepeatStart { .. }
            | CompiledNodeKind::ErrorHandler { .. }
            | CompiledNodeKind::Jump { .. } => Ok(()),
            CompiledNodeKind::Copy { .. }
            | CompiledNodeKind::BuildObject { .. }
            | CompiledNodeKind::BuildList { .. }
            | CompiledNodeKind::Do { .. }
            | CompiledNodeKind::ChooseSlot { .. }
            | CompiledNodeKind::Finish { .. } => self.check_value_kind(node),
            CompiledNodeKind::ForEachStart { .. }
            | CompiledNodeKind::ForEachNext { .. }
            | CompiledNodeKind::ForEachJoin { .. }
            | CompiledNodeKind::TogetherBranch { .. }
            | CompiledNodeKind::TogetherJoin { .. }
            | CompiledNodeKind::CollectStart { .. }
            | CompiledNodeKind::CollectPage { .. }
            | CompiledNodeKind::CollectNext { .. }
            | CompiledNodeKind::CollectFinish { .. } => self.check_collection_kind(node),
            CompiledNodeKind::ForEachConcurrentStart { .. }
            | CompiledNodeKind::ConcurrentLaneEnd { .. } => self.check_concurrent_kind(node),
            CompiledNodeKind::ReduceStart { .. }
            | CompiledNodeKind::ReduceNext { .. }
            | CompiledNodeKind::ReduceFinish { .. }
            | CompiledNodeKind::RepeatAttempt { .. }
            | CompiledNodeKind::RepeatCheck { .. }
            | CompiledNodeKind::RepeatFinish { .. } => self.check_loop_kind(node),
            CompiledNodeKind::WaitUntil { .. }
            | CompiledNodeKind::WaitEvent { .. }
            | CompiledNodeKind::Ask { .. }
            | CompiledNodeKind::AskResume { .. }
            | CompiledNodeKind::RetryCheck { .. } => self.check_suspend_kind(node),
            _ => self.audit_unsupported(node),
        }
    }
}
mod kinds;

#[cfg(test)]
mod tests {
    use super::PossiblySkippedOutputs;
    use crate::{CompileError, compile_workflow};
    use std::collections::HashSet;
    use vb_core::ids::{BranchCount, FanoutLimit, SlotIdx, StepIdx};
    use vb_core::workflow::{
        CompiledNode, CompiledNodeKind, ErrorRouting, NodeContinuation, NodeOutput, NodeRouting,
        WorkflowIrProfile,
    };

    fn make_node(kind: CompiledNodeKind) -> CompiledNode {
        CompiledNode {
            id: StepIdx::new(0),
            kind,
            output: NodeOutput::Discard,
            routing: NodeRouting {
                next: NodeContinuation::End,
                error: ErrorRouting::None,
            },
            retry: None,
        }
    }

    #[test]
    fn check_node_handles_all_concurrent_v3_variants() -> Result<(), String> {
        let skipped = SlotIdx::new(3);
        let safe = SlotIdx::new(1);
        let audit = PossiblySkippedOutputs {
            slots: HashSet::from([skipped]),
        };

        let no_slot_reads = [
            CompiledNodeKind::TogetherConcurrentStart {
                branches: Box::from([StepIdx::new(1), StepIdx::new(2)]),
                join: StepIdx::new(5),
            },
            CompiledNodeKind::FirstSuccessStart {
                branches: Box::from([StepIdx::new(1), StepIdx::new(2)]),
                join: StepIdx::new(5),
            },
            CompiledNodeKind::ConcurrentGroupJoin {
                owner: StepIdx::new(0),
            },
            CompiledNodeKind::ConcurrentLaneEnd {
                owner: StepIdx::new(0),
                result: None,
            },
            CompiledNodeKind::ConcurrentLaneEnd {
                owner: StepIdx::new(0),
                result: Some(safe),
            },
            CompiledNodeKind::ForEachConcurrentStart {
                input: safe,
                item_slot: SlotIdx::new(2),
                limit: FanoutLimit::new(4),
                at_once: BranchCount::new(2),
                body: StepIdx::new(1),
                join: StepIdx::new(3),
            },
        ];
        for kind in no_slot_reads {
            audit
                .check_node(&make_node(kind))
                .map_err(|err| format!("expected Ok for safe concurrent node, got {err}"))?;
        }

        let bad_start = make_node(CompiledNodeKind::ForEachConcurrentStart {
            input: skipped,
            item_slot: SlotIdx::new(2),
            limit: FanoutLimit::new(4),
            at_once: BranchCount::new(2),
            body: StepIdx::new(1),
            join: StepIdx::new(3),
        });
        assert!(matches!(
            audit.check_node(&bad_start),
            Err(CompileError::PossiblySkippedReference {
                slot,
                consumer: "foreachconcurrentstart.input",
            }) if slot == skipped
        ));

        let bad_lane_end = make_node(CompiledNodeKind::ConcurrentLaneEnd {
            owner: StepIdx::new(0),
            result: Some(skipped),
        });
        assert!(matches!(
            audit.check_node(&bad_lane_end),
            Err(CompileError::PossiblySkippedReference {
                slot,
                consumer: "concurrentlaneend.result",
            }) if slot == skipped
        ));

        Ok(())
    }

    #[test]
    fn conditional_do_with_concurrent_for_each_compiles_when_unreferenced() -> Result<(), String> {
        let source = "\
version: velvet-ballistics/v1
name: skipped_with_concurrent_foreach
when: {manual: {}}
inputs:
  flag: {is: boolean}
  items: {is: list, of: any, max: 4}
steps:
  - id: maybe_ping
    if: '$input.flag'
    do:
      action: '1'
      with: {}
  - id: seed
    set: {output: base, value: '42'}
  - id: outer
    for_each:
      input: '$input.items'
      variable: entry
      at_once: 2
      steps:
        - id: leaf
          set: {output: picked, value: '$entry'}
  - id: done
    finish: {result: '$base'}
";
        let workflow = compile_workflow(source.as_bytes())
            .map_err(|err| format!("expected concurrent workflow to compile: {err}"))?;
        assert_eq!(workflow.ir_profile(), WorkflowIrProfile::ConcurrentV3);
        Ok(())
    }
}
