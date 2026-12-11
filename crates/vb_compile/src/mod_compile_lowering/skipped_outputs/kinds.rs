use super::PossiblySkippedOutputs;
use crate::CompileError;
use vb_core::{CompiledNode, CompiledNodeKind, SlotIdx};

impl PossiblySkippedOutputs {
    pub(super) fn check_value_kind(&self, node: &CompiledNode) -> Result<(), CompileError> {
        match &node.kind {
            CompiledNodeKind::Copy { source } => self.check(*source, "copy.source"),
            CompiledNodeKind::BuildObject { fields } => self.check_build_object(fields),
            CompiledNodeKind::BuildList { items } => self.check_build_list(items),
            CompiledNodeKind::Do { input, .. } => self.check(*input, "do.input"),
            CompiledNodeKind::ChooseSlot { branches, .. } => self.check_choose_slot(branches),
            CompiledNodeKind::Finish { result } => self.check(*result, "finish.result"),
            _ => self.audit_unsupported(node),
        }
    }

    pub(super) fn check_collection_kind(&self, node: &CompiledNode) -> Result<(), CompileError> {
        match &node.kind {
            CompiledNodeKind::ForEachStart { input, .. } => {
                self.check(*input, "foreachstart.input")
            }
            CompiledNodeKind::ForEachNext { iterator_slot, .. } => {
                self.check(*iterator_slot, "foreachnext.iterator")
            }
            CompiledNodeKind::ForEachJoin { output } => self.check(*output, "foreachjoin.output"),
            CompiledNodeKind::TogetherBranch { accumulator, .. } => {
                self.check(*accumulator, "togetherbranch.accumulator")
            }
            CompiledNodeKind::TogetherJoin { accumulator, .. } => {
                self.check(*accumulator, "togetherjoin.accumulator")
            }
            CompiledNodeKind::CollectStart { source, .. } => {
                self.check(*source, "collectstart.source")
            }
            CompiledNodeKind::CollectPage { collector_slot, .. } => {
                self.check(*collector_slot, "collectpage.collector")
            }
            CompiledNodeKind::CollectNext { collector_slot, .. } => {
                self.check(*collector_slot, "collectnext.collector")
            }
            CompiledNodeKind::CollectFinish { collector_slot } => {
                self.check(*collector_slot, "collectfinish.collector")
            }
            _ => self.audit_unsupported(node),
        }
    }

    pub(super) fn check_concurrent_kind(&self, node: &CompiledNode) -> Result<(), CompileError> {
        match &node.kind {
            CompiledNodeKind::ForEachConcurrentStart { input, .. } => {
                self.check(*input, "foreachconcurrentstart.input")
            }
            CompiledNodeKind::ConcurrentLaneEnd {
                result: Some(slot), ..
            } => self.check(*slot, "concurrentlaneend.result"),
            CompiledNodeKind::ConcurrentLaneEnd { result: None, .. } => Ok(()),
            _ => self.audit_unsupported(node),
        }
    }

    pub(super) fn check_loop_kind(&self, node: &CompiledNode) -> Result<(), CompileError> {
        match &node.kind {
            CompiledNodeKind::ReduceStart { input, .. } => self.check(*input, "reducestart.input"),
            CompiledNodeKind::ReduceNext {
                iterator_slot,
                accumulator,
                ..
            } => self.check_reduce_next(iterator_slot, accumulator),
            CompiledNodeKind::ReduceFinish { accumulator } => {
                self.check(*accumulator, "reducefinish.accumulator")
            }
            CompiledNodeKind::RepeatAttempt { attempt_slot, .. } => {
                self.check(*attempt_slot, "repeatattempt.attempt")
            }
            CompiledNodeKind::RepeatCheck { attempt_slot, .. } => {
                self.check(*attempt_slot, "repeatcheck.attempt")
            }
            CompiledNodeKind::RepeatFinish { result } => self.check(*result, "repeatfinish.result"),
            _ => self.audit_unsupported(node),
        }
    }

    pub(super) fn check_suspend_kind(&self, node: &CompiledNode) -> Result<(), CompileError> {
        match &node.kind {
            CompiledNodeKind::WaitUntil { deadline_slot } => {
                self.check(*deadline_slot, "waituntil.deadline")
            }
            CompiledNodeKind::WaitEvent {
                event,
                timeout_slot,
            } => self.check_wait_event(event, timeout_slot),
            CompiledNodeKind::Ask {
                prompt,
                timeout_slot,
            } => self.check_ask(prompt, timeout_slot),
            CompiledNodeKind::AskResume { answer } => self.check(*answer, "askresume.answer"),
            CompiledNodeKind::RetryCheck { policy_slot, .. } => {
                self.check(*policy_slot, "retrycheck.policy")
            }
            _ => self.audit_unsupported(node),
        }
    }

    pub(super) fn audit_unsupported(&self, _node: &CompiledNode) -> Result<(), CompileError> {
        Err(CompileError::ExpressionLoweringUnsupported {
            feature: Box::from("skipped-output audit node kind"),
        })
    }

    pub(super) fn check_build_object(
        &self,
        fields: &[(vb_core::SymbolId, SlotIdx)],
    ) -> Result<(), CompileError> {
        for (_name, slot) in fields.iter() {
            self.check(*slot, "buildobject.field")?;
        }
        Ok(())
    }

    pub(super) fn check_build_list(&self, items: &[SlotIdx]) -> Result<(), CompileError> {
        for slot in items.iter() {
            self.check(*slot, "buildlist.item")?;
        }
        Ok(())
    }

    pub(super) fn check_choose_slot(
        &self,
        branches: &[vb_core::SlotBranch],
    ) -> Result<(), CompileError> {
        for branch in branches.iter() {
            self.check(branch.condition, "chooseslot.condition")?;
        }
        Ok(())
    }

    pub(super) fn check_reduce_next(
        &self,
        iterator_slot: &SlotIdx,
        accumulator: &SlotIdx,
    ) -> Result<(), CompileError> {
        self.check(*iterator_slot, "reducenext.iterator")?;
        self.check(*accumulator, "reducenext.accumulator")
    }

    pub(super) fn check_wait_event(
        &self,
        event: &SlotIdx,
        timeout_slot: &vb_core::Deadline,
    ) -> Result<(), CompileError> {
        self.check(*event, "waitevent.event")?;
        if let Some(ts) = timeout_slot.slot() {
            self.check(ts, "waitevent.timeout")?;
        }
        Ok(())
    }

    pub(super) fn check_ask(
        &self,
        prompt: &SlotIdx,
        timeout_slot: &vb_core::Deadline,
    ) -> Result<(), CompileError> {
        self.check(*prompt, "ask.prompt")?;
        if let Some(ts) = timeout_slot.slot() {
            self.check(ts, "ask.timeout")?;
        }
        Ok(())
    }
}
