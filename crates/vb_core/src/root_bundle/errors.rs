use thiserror::Error;

use crate::errors::CoreError;
use crate::ids::{BlobId, ListId, ObjectId, SlotIdx, SymbolId};
use crate::value::{SlotValue, Taint};
use crate::workflow::InputSlotKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArenaNode {
    Symbol(SymbolId),
    List(ListId),
    Object(ObjectId),
    Blob(BlobId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueKind {
    Null,
    Bool,
    I64,
    F64,
    Symbol,
    List,
    Object,
    Blob,
}

impl ValueKind {
    pub(super) fn of(value: SlotValue) -> Self {
        match value {
            SlotValue::Null => Self::Null,
            SlotValue::Bool(_) => Self::Bool,
            SlotValue::I64(_) => Self::I64,
            SlotValue::F64(_) => Self::F64,
            SlotValue::Symbol(_) => Self::Symbol,
            SlotValue::List(_) => Self::List,
            SlotValue::Object(_) => Self::Object,
            SlotValue::Blob(_) => Self::Blob,
        }
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum OwnedRootBundleError {
    #[error("cap mismatch: checkpoint {checkpoint_cap} vs workflow {workflow_max_slots}")]
    CapMismatch {
        checkpoint_cap: u64,
        workflow_max_slots: u64,
    },

    #[error("arena entry count overflowed u64")]
    ArenaCountOverflow,

    #[error("arena entries {count} exceed cap {limit}")]
    ArenaLimit { count: u64, limit: u64 },

    #[error("blob {blob:?} length {len} exceeds workflow cap {limit}")]
    BlobLimit { blob: BlobId, len: u64, limit: u64 },

    #[error("checkpoint validation failed: {0}")]
    Checkpoint(CoreError),

    #[error("root slot {slot:?} out of range (max {max})")]
    RootSlotOutOfRange { slot: SlotIdx, max: u16 },

    #[error("duplicate root slot {slot:?}")]
    RootSlotDuplicate { slot: SlotIdx },

    #[error("missing root for declared slot {slot:?}")]
    RootSlotMissing { slot: SlotIdx },

    #[error("extra root slot {slot:?} not declared in workflow")]
    RootSlotExtra { slot: SlotIdx },

    #[error("slot {slot:?} kind mismatch: expected {expected:?} got {actual:?}")]
    RootKindMismatch {
        slot: SlotIdx,
        expected: InputSlotKind,
        actual: ValueKind,
    },

    #[error("slot {slot:?} input constraint mismatch: {issue:?}")]
    RootConstraintMismatch {
        slot: SlotIdx,
        issue: crate::input_validation::InputValueIssue,
    },

    #[error("graph cycle detected at node {node:?}")]
    GraphCycle { node: ArenaNode },

    #[error(
        "graph depth {depth} at node {node:?} exceeds limit {}",
        crate::limits::MAX_VALUE_DEPTH
    )]
    GraphDepth { node: ArenaNode, depth: u32 },

    #[error("graph edge work count overflowed u64")]
    GraphEdgeWorkOverflow,

    #[error("graph edge work {edges} exceeds limit {limit}")]
    GraphEdgeWorkExceeded { edges: u64, limit: u64 },

    #[error("unreachable arena node {node:?}")]
    GraphUnreachable { node: ArenaNode },

    #[error("object {object:?} has duplicate key {key:?}")]
    GraphDuplicateObjectKey { object: ObjectId, key: SymbolId },

    #[error("slot {slot:?} taint mismatch: expected {expected:?} got {actual:?}")]
    TaintMismatch {
        slot: SlotIdx,
        expected: Taint,
        actual: Taint,
    },
}
