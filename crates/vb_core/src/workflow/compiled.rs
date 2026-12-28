#![forbid(unsafe_code)]

#[path = "bound_symbols.rs"]
mod bound_symbols;
#[path = "concurrent_requirements.rs"]
mod concurrent_requirements;
#[path = "profile_construct.rs"]
mod profile_construct;
pub use bound_symbols::{VersionedWorkflowParts, WorkflowIrV2};
pub use concurrent_requirements::ConcurrentRequirements;

use super::validate::{validate_budget, validate_input_slots, validate_parts};
use super::{
    AccessorProgram, CompiledInputSlot, CompiledLoopRegion, CompiledNode, CompiledNodeKind,
    ExprProgram, LoopRegionSlot, ResourceContract, WorkflowError, WorkflowParts,
};
use super::{cursor_ownership, loop_regions, retry_policy, slot_flow, source_metadata};
use crate::ids::{AccessorIdx, ConstIdx, ExprIdx, SlotIdx, StepIdx, WorkflowDigest};
use crate::value::ConstValue;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledWorkflow {
    name: Box<str>,
    digest: WorkflowDigest,
    semantic_source_identity: Option<WorkflowDigest>,
    source_metadata: Option<Box<source_metadata::WorkflowSourceMetadata>>,
    nodes: Box<[CompiledNode]>,
    expressions: Box<[ExprProgram]>,
    accessors: Box<[AccessorProgram]>,
    constants: Box<[ConstValue]>,
    slot_count: u16,
    symbols_count: u32,
    entry: StepIdx,
    resource_contract: ResourceContract,
    step_names: Box<[Box<str>]>,
    input_slots: Box<[CompiledInputSlot]>,
    loop_slots: Box<[LoopRegionSlot]>,
    source_symbols: Option<source_metadata::WorkflowSourceMetadata>,
    profile: super::WorkflowIrProfile,
    concurrent_requirements: Option<ConcurrentRequirements>,
}

impl CompiledWorkflow {
    pub fn try_from_parts(parts: WorkflowParts) -> Result<Self, WorkflowError> {
        Self::try_from_parts_for_profile(parts, super::WorkflowIrProfile::LegacyV2)
    }

    pub fn try_from_concurrent_parts(parts: WorkflowParts) -> Result<Self, WorkflowError> {
        Self::try_from_parts_for_profile(parts, super::WorkflowIrProfile::ConcurrentV3)
    }

    #[must_use]
    pub const fn ir_profile(&self) -> super::WorkflowIrProfile {
        self.profile
    }

    #[cfg(feature = "test-util")]
    pub fn from_parts_unchecked(parts: WorkflowParts) -> Self {
        Self {
            name: parts.name,
            digest: parts.digest,
            semantic_source_identity: parts.semantic_source_identity,
            source_metadata: parts.source_metadata,
            nodes: parts.nodes,
            expressions: parts.expressions,
            accessors: parts.accessors,
            constants: parts.constants,
            slot_count: parts.slot_count,
            symbols_count: parts.symbols_count,
            entry: parts.entry,
            resource_contract: parts.resource_contract,
            step_names: parts.step_names,
            input_slots: parts.input_slots,
            loop_slots: Box::new([]),
            source_symbols: None,
            profile: super::WorkflowIrProfile::LegacyV2,
            concurrent_requirements: None,
        }
    }

    #[cfg(kani)]
    pub fn kani_from_parts_unchecked(parts: WorkflowParts) -> Self {
        Self {
            name: parts.name,
            digest: parts.digest,
            semantic_source_identity: parts.semantic_source_identity,
            source_metadata: parts.source_metadata,
            nodes: parts.nodes,
            expressions: parts.expressions,
            accessors: parts.accessors,
            constants: parts.constants,
            slot_count: parts.slot_count,
            symbols_count: parts.symbols_count,
            entry: parts.entry,
            resource_contract: parts.resource_contract,
            step_names: parts.step_names,
            input_slots: parts.input_slots,
            loop_slots: Box::new([]),
            source_symbols: None,
            profile: super::WorkflowIrProfile::LegacyV2,
            concurrent_requirements: None,
        }
    }

    #[must_use]
    pub const fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub const fn digest(&self) -> WorkflowDigest {
        self.digest
    }

    #[must_use]
    pub const fn semantic_source_identity(&self) -> Option<WorkflowDigest> {
        self.semantic_source_identity
    }

    #[must_use]
    pub const fn entry(&self) -> StepIdx {
        self.entry
    }

    #[must_use]
    pub const fn slot_count(&self) -> u16 {
        self.slot_count
    }

    #[must_use]
    pub const fn symbols_count(&self) -> u32 {
        self.symbols_count
    }

    #[must_use]
    pub fn node_count(&self) -> u16 {
        u16::try_from(self.nodes.len()).map_or(u16::MAX, |value| value)
    }

    #[must_use]
    pub(crate) fn nodes(&self) -> &[CompiledNode] {
        &self.nodes
    }

    #[must_use]
    pub fn node(&self, step: StepIdx) -> Option<&CompiledNode> {
        Self::node_at(&self.nodes, step)
    }

    pub(crate) fn node_at<T>(nodes: &[T], step: StepIdx) -> Option<&T> {
        nodes.get(step.as_usize())
    }

    #[must_use]
    pub fn ask_resume(&self, step: StepIdx) -> Option<(StepIdx, SlotIdx, Option<SlotIdx>)> {
        let ask = self.node(step)?;
        let CompiledNodeKind::Ask { timeout_slot, .. } = ask.kind else {
            return None;
        };
        let resume = ask.routing.next.step()?;
        let CompiledNodeKind::AskResume { answer } = self.node(resume)?.kind else {
            return None;
        };
        Some((resume, answer, timeout_slot.slot()))
    }

    #[must_use]
    pub fn expression(&self, expr: ExprIdx) -> Option<&ExprProgram> {
        self.expressions.get(expr.as_usize())
    }

    #[must_use]
    pub fn accessor(&self, accessor: AccessorIdx) -> Option<&AccessorProgram> {
        self.accessors.get(accessor.as_usize())
    }

    #[must_use]
    pub fn constant(&self, constant: ConstIdx) -> Option<&ConstValue> {
        self.constants.get(constant.as_usize())
    }

    #[must_use]
    pub fn step_name(&self, step: StepIdx) -> Option<&str> {
        self.step_names.get(step.as_usize()).map(|s| s.as_ref())
    }

    #[must_use]
    pub const fn resource_contract(&self) -> ResourceContract {
        self.resource_contract
    }

    #[must_use]
    pub fn input_slots(&self) -> &[CompiledInputSlot] {
        self.input_slots.as_ref()
    }

    #[must_use]
    pub fn loop_region(&self, control: StepIdx) -> Option<&CompiledLoopRegion> {
        self.loop_slot(control)?.region()
    }

    #[must_use]
    pub fn nested_activation_blocked(&self, step: StepIdx) -> Option<bool> {
        Some(self.loop_slot(step)?.is_nested_entry())
    }

    #[must_use]
    pub fn loop_slot(&self, step: StepIdx) -> Option<&LoopRegionSlot> {
        self.loop_slots.get(step.as_usize())
    }

    #[must_use]
    pub fn to_parts(&self) -> WorkflowParts {
        WorkflowParts {
            name: self.name.clone(),
            digest: self.digest,
            semantic_source_identity: self.semantic_source_identity,
            source_metadata: self.source_metadata.clone(),
            nodes: self.nodes.clone(),
            expressions: self.expressions.clone(),
            accessors: self.accessors.clone(),
            constants: self.constants.clone(),
            slot_count: self.slot_count,
            symbols_count: self.symbols_count,
            entry: self.entry,
            resource_contract: self.resource_contract,
            step_names: self.step_names.clone(),
            input_slots: self.input_slots.clone(),
        }
    }
    #[must_use]
    pub fn source_metadata(&self) -> Option<&source_metadata::WorkflowSourceMetadata> {
        self.source_metadata.as_deref()
    }

    #[must_use]
    pub fn resolved_error_slot(&self, node: &CompiledNode) -> Option<SlotIdx> {
        resolved_error_slot(&self.nodes, node)
    }
}

pub(crate) fn resolved_error_slot(nodes: &[CompiledNode], node: &CompiledNode) -> Option<SlotIdx> {
    node.routing.error.error_slot().or_else(|| {
        nodes.iter().find(|candidate| {
            matches!(candidate.kind, CompiledNodeKind::ErrorHandler { body, .. } if body == node.id)
        }).and_then(|wrapper| wrapper.routing.error.error_slot())
    })
}

#[cfg(all(test, not(kani)))]
#[path = "borrowed_budget_tests.rs"]
mod borrowed_budget_tests;
