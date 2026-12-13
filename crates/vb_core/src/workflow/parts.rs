#![forbid(unsafe_code)]

use super::{CompiledInputSlot, CompiledNode, ExprProgram, ResourceContract};
use crate::ids::{SlotIdx, StepIdx, SymbolId, WorkflowDigest};
use crate::value::ConstValue;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowParts {
    pub name: Box<str>,
    pub digest: WorkflowDigest,
    pub semantic_source_identity: Option<WorkflowDigest>,
    pub source_metadata: Option<Box<super::source_metadata::WorkflowSourceMetadata>>,
    pub nodes: Box<[CompiledNode]>,
    pub expressions: Box<[ExprProgram]>,
    pub accessors: Box<[AccessorProgram]>,
    pub constants: Box<[ConstValue]>,
    pub slot_count: u16,
    pub symbols_count: u32,
    pub entry: StepIdx,
    pub resource_contract: ResourceContract,
    pub step_names: Box<[Box<str>]>,
    #[serde(default)]
    pub input_slots: Box<[CompiledInputSlot]>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccessorProgram {
    pub root: SlotIdx,
    pub path: Box<[PathSegment]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum PathSegment {
    Field(SymbolId),
    Index(u32),
}
