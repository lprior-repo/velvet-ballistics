use super::{CompiledNode, WorkflowParts};
use crate::ids::{SlotIdx, StepIdx};
use thiserror::Error;

mod budget;
mod compound;
mod concurrent;
mod evidence;
mod expression;
mod fact_policy;
mod facts;
pub(super) mod graph;
#[cfg(test)]
mod mutation_cases_tests;
mod solve;
mod transfer;

use facts::{Fact, Facts};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotFlowFailure {
    UninitializedRead,
    IncompatibleType,
    ConflictingConstantWrites,
    InvalidReference,
    UnsupportedSemantics,
    AnalysisCapacity,
}

#[derive(Debug, Clone, Error, PartialEq, Eq)]
#[error("slot flow at {step:?}, slot {slot:?}: {reason:?}")]
pub struct SlotFlowError {
    pub step: StepIdx,
    pub slot: Option<SlotIdx>,
    pub reason: SlotFlowFailure,
}

type FlowResult<T> = Result<T, SlotFlowError>;

fn failure(step: StepIdx, slot: Option<SlotIdx>, reason: SlotFlowFailure) -> SlotFlowError {
    SlotFlowError { step, slot, reason }
}

fn capacity() -> SlotFlowError {
    failure(StepIdx::new(0), None, SlotFlowFailure::AnalysisCapacity)
}

pub fn validate_slot_flow(parts: &WorkflowParts) -> FlowResult<()> {
    if parts
        .nodes
        .iter()
        .any(|node| matches!(node.kind, super::concurrent_bootstrap::kinds!()))
    {
        return concurrent::validate(parts);
    }
    solve::validate(parts)
}

struct Context<'a> {
    parts: &'a WorkflowParts,
    node: &'a CompiledNode,
    state: Facts,
    partial: Facts,
    checking: bool,
}

impl Context<'_> {
    fn error(&self, slot: Option<SlotIdx>, reason: SlotFlowFailure) -> SlotFlowError {
        failure(self.node.id, slot, reason)
    }

    fn read(&self, slot: SlotIdx) -> FlowResult<Fact> {
        let fact = self.peek(slot)?;
        if !fact_policy::readable(self.checking, fact.absent) {
            return Err(self.error(Some(slot), SlotFlowFailure::UninitializedRead));
        }
        Ok(fact)
    }

    fn peek(&self, slot: SlotIdx) -> FlowResult<Fact> {
        self.state
            .get(slot.as_usize())
            .copied()
            .ok_or_else(|| self.error(Some(slot), SlotFlowFailure::InvalidReference))
    }

    fn require(&self, fact: Fact, allowed: u16) -> FlowResult<()> {
        if !fact_policy::compatible_kinds(self.checking, fact.kinds, allowed, Fact::DYNAMIC) {
            return Err(self.error(None, SlotFlowFailure::IncompatibleType));
        }
        Ok(())
    }

    fn typed_read(&self, slot: SlotIdx, allowed: u16) -> FlowResult<Fact> {
        let fact = self.read(slot)?;
        self.require(fact, allowed)?;
        Ok(fact)
    }

    fn write(&mut self, slot: SlotIdx, fact: Fact, partial: bool) -> FlowResult<()> {
        let error = self.error(Some(slot), SlotFlowFailure::InvalidReference);
        *self
            .state
            .get_mut(slot.as_usize())
            .ok_or_else(|| error.clone())? = fact;
        if partial {
            let prior = self.partial.get_mut(slot.as_usize()).ok_or(error)?;
            prior.kinds |= fact.kinds;
        }
        Ok(())
    }

    fn output(&mut self, fact: Fact) -> FlowResult<()> {
        self.output_with_partial(fact, true)
    }

    fn success_output(&mut self, fact: Fact) -> FlowResult<()> {
        self.output_with_partial(fact, false)
    }

    fn output_with_partial(&mut self, fact: Fact, partial: bool) -> FlowResult<()> {
        let slot = self
            .node
            .output
            .slot()
            .ok_or_else(|| self.error(None, SlotFlowFailure::InvalidReference))?;
        self.write(slot, fact, partial)
    }
}
