#![forbid(unsafe_code)]

use super::{ContractResource, InputConstraintIssue, InputSlotKind};
use crate::budget::BudgetDimension;
use crate::errors::CoreError;
use crate::ids::{ConstIdx, SlotIdx, StepIdx, SymbolId};
use thiserror::Error;

#[derive(Debug, Clone, Error, PartialEq, Eq)]
#[non_exhaustive]
pub enum WorkflowError {
    #[error("concurrent node {step:?} requires the concurrent execution profile")]
    ConcurrentProfileRequired { step: StepIdx },
    #[error("invalid symbol metadata: {source}")]
    InvalidSymbolMetadata {
        source: super::source_metadata::SourceMetadataError,
    },
    #[error("step {writer:?} writes loop cursor slot {slot:?} owned by step {owner:?}")]
    LoopCursorForeignWrite {
        owner: StepIdx,
        writer: StepIdx,
        slot: SlotIdx,
    },
    #[error(
        "step {writer:?} in a lane writes slot {slot:?} that step {assigned:?} assigns outside the lane"
    )]
    LaneSlotForeignWrite {
        assigned: StepIdx,
        writer: StepIdx,
        slot: SlotIdx,
    },
    #[error("invalid compiled retry policy at {step:?}")]
    RetryPolicy { step: StepIdx },
    #[error("source metadata: {detail}")]
    SourceMetadata { detail: Box<str> },
    #[error(transparent)]
    SlotFlow(#[from] super::SlotFlowError),
    #[error(transparent)]
    ConcurrentAnalysis(#[from] super::ConcurrentAnalysisError),

    #[error("step {writer:?} wrote to repeat counter slot {slot:?} owned by step {owner:?}")]
    RepeatCounterForeignWrite {
        owner: StepIdx,
        writer: StepIdx,
        slot: SlotIdx,
    },
    #[error("compiled workflow must contain at least one node")]
    EmptyNodes,
    #[error("entry step {entry:?} is outside the node array")]
    EntryOutOfBounds { entry: StepIdx },
    #[error("node target step {step:?} is outside the node array")]
    StepOutOfBounds { step: StepIdx },
    #[error("slot {slot:?} is outside slot_count")]
    SlotOutOfBounds { slot: SlotIdx },
    #[error("constant {constant:?} is outside the constant pool")]
    ConstOutOfBounds { constant: ConstIdx },
    #[error("node id mismatch: expected {expected:?}, found {actual:?}")]
    NodeIdMismatch { expected: StepIdx, actual: StepIdx },
    #[error("expression program is invalid: {0}")]
    Expression(#[from] CoreError),
    #[error("resource contract exceeded: {resource}")]
    ResourceContractExceeded { resource: ContractResource },
    #[error("resource contract exceeds hard limit: {resource}")]
    ResourceContractTooLarge { resource: ContractResource },
    #[error("branch table must contain a branch or otherwise target")]
    EmptyBranchTable,
    #[error("node {step:?} is not reachable from the entry step")]
    UnreachableNode { step: StepIdx },
    #[error("node {step:?} cannot finish because it lacks required output or continuation")]
    UnfinishableNode { step: StepIdx },
    #[error("backward edge from {from:?} to {to:?}")]
    BackwardEdge { from: StepIdx, to: StepIdx },

    #[error("reduce node {step:?} aliases body and done at {target:?}")]
    ReduceBranchTargetAlias { step: StepIdx, target: StepIdx },
    #[error("for_each_next node {step:?} aliases body and done at {target:?}")]
    ForEachBranchTargetAlias { step: StepIdx, target: StepIdx },
    #[error("inner loop at {inner:?} exceeds outer loop done at {outer_done:?}")]
    ImproperLoopNesting { inner: StepIdx, outer_done: StepIdx },
    #[error("budget policy exceeded: {detail}")]
    BudgetPolicyExceeded { detail: BudgetDimension },
    #[error("budget step count overflow: {actual} cannot be represented")]
    StepCountOverflow { actual: u64 },
    #[error("nesting depth overflow: {depth} cannot be incremented past u16::MAX")]
    DepthOverflow { depth: u16 },
    #[error("symbol {symbol:?} exceeds symbols_count")]
    SymbolOutOfBounds { symbol: SymbolId },
    #[error("accessor path depth {depth} exceeds maximum {max}")]
    AccessorPathTooDeep { depth: usize, max: usize },
    #[error(
        "jump cycle detected: {step:?} jumps to {target:?} which is already in the current traversal path"
    )]
    JumpCycle { step: StepIdx, target: StepIdx },
    #[error("nested TogetherStart: outer {outer:?} contains inner {inner:?}")]
    NestedTogether { outer: StepIdx, inner: StepIdx },
    #[error("input slot {slot:?} kind {kind:?} is outside slot_count")]
    InputSlotOutOfBounds { slot: SlotIdx, kind: InputSlotKind },
    #[error("duplicate input slot {slot:?} kind {kind:?}")]
    DuplicateInputSlot { slot: SlotIdx, kind: InputSlotKind },
    #[error("input slots out of canonical order: {prev_slot:?} followed by {curr_slot:?}")]
    NonCanonicalInputSlotOrder {
        prev_slot: SlotIdx,
        curr_slot: SlotIdx,
    },
    #[error("input slot {slot:?} has inconsistent constraint: {issue:?}")]
    InconsistentInputConstraint {
        slot: SlotIdx,
        issue: InputConstraintIssue,
    },
    #[error("loop control step {control:?} is unpaired")]
    LoopRegionUnpaired { control: StepIdx },
    #[error("loop region at {control:?} crosses from {from:?} to {to:?}")]
    LoopRegionCrossing {
        control: StepIdx,
        from: StepIdx,
        to: StepIdx,
    },
    #[error("loop control step {control:?} references unsupported step {step:?}")]
    LoopRegionUnsupported { control: StepIdx, step: StepIdx },
    #[error("concurrent group {owner:?} lane step {step:?} cannot suspend")]
    ConcurrentLaneSuspension { owner: StepIdx, step: StepIdx },
}
