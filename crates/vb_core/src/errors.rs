#![forbid(unsafe_code)]

mod codes;
mod kinds;

pub use kinds::{CompilePrimitive, InvariantKind};

use crate::UtcTimestamp;
use crate::action::{ActionFailureReport, ActionResumeReport};
use crate::capability::{Capability, CapabilitySet};
use crate::diagnostic::DiagnosticCode;
use crate::ids::{
    ActionId, BlobId, ConstIdx, EventSeq, ExprIdx, ListId, ObjectId, RunId, SlotIdx, StepIdx,
    SymbolId,
};
use crate::span::SpanError;
use thiserror::Error;

pub type CoreResult<T> = Result<T, CoreError>;

pub type EngineError = CoreError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum CollectPageOrderViolationKind {
    OutOfOrder,
    Duplicate,
    Stale,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum CollectExtraHydrationFailureKind {
    EmptyExtra,
    DecodeFailed,
    RunMismatch { expected: RunId, actual: RunId },
    SlotMismatch { expected: SlotIdx, actual: SlotIdx },
    CurrentPageMismatch { expected: ListId, actual: ListId },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectEvidenceCapacityExceeded {
    pub run_id: crate::ids::RunId,
    pub slot: crate::ids::SlotIdx,
    pub capacity: usize,
    pub len: usize,
    pub required: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LifecycleStorageUnavailable {
    pub code: DiagnosticCode,
    pub context: String,
    pub timestamp: UtcTimestamp,
    pub bead_id: Option<RunId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LifecycleDuplicateRequest {
    pub code: DiagnosticCode,
    pub context: String,
    pub timestamp: UtcTimestamp,
    pub bead_id: Option<RunId>,
    pub command: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LifecycleStaleRequest {
    pub code: DiagnosticCode,
    pub context: String,
    pub timestamp: UtcTimestamp,
    pub bead_id: Option<RunId>,
    pub command: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LifecycleInvalidTransition {
    pub code: DiagnosticCode,
    pub context: String,
    pub timestamp: UtcTimestamp,
    pub bead_id: Option<RunId>,
    pub command: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalWriteFailure {
    pub code: DiagnosticCode,
    pub context: String,
    pub timestamp: UtcTimestamp,
    pub bead_id: Option<RunId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayCorruption {
    pub code: DiagnosticCode,
    pub context: String,
    pub timestamp: UtcTimestamp,
    pub bead_id: Option<RunId>,
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum CoreError {
    #[error("invalid program counter: {step:?}")]
    InvalidProgramCounter { step: StepIdx },
    #[error("missing next step for {step:?}")]
    MissingNextStep { step: StepIdx },
    #[error("slot index out of bounds: {slot:?}")]
    SlotOutOfBounds { slot: SlotIdx },
    #[error("slot not initialized: {slot:?}")]
    SlotUninitialized { slot: SlotIdx },
    #[error("expression index out of bounds: {expr:?}")]
    ExprOutOfBounds { expr: ExprIdx },
    #[error("constant index out of bounds: {index:?}")]
    ConstOutOfBounds { index: ConstIdx },
    #[error("missing output slot for {step:?}")]
    MissingOutputSlot { step: StepIdx },
    #[error("step state index out of bounds: {step:?}")]
    StepStateOutOfBounds { step: StepIdx },
    #[error("type mismatch: expected {expected}, found {found}")]
    TypeMismatch {
        expected: &'static str,
        found: &'static str,
    },
    #[error("type mismatch: expected boolean, found slot {slot:?}")]
    NonBoolCondition { slot: SlotIdx },
    #[error("division by zero")]
    DivisionByZero,
    #[error("integer overflow")]
    IntegerOverflow,
    #[error("non-finite number is not allowed")]
    NonFiniteNumber,
    #[error("step budget exhausted")]
    StepBudgetExhausted,
    #[error("step counter overflow")]
    StepCounterOverflow,
    #[error("queue full")]
    QueueFull,
    #[error("resource limit exceeded: {resource}")]
    ResourceLimitExceeded { resource: &'static str },
    #[error("allocation failed")]
    AllocationFailed,
    #[error("expression stack overflow: max {max}")]
    ExpressionStackOverflow { max: u8 },
    #[error("expression stack underflow")]
    ExpressionStackUnderflow,
    #[error("invalid compiled workflow: {reason}")]
    InvalidCompiledWorkflow { reason: &'static str },
    #[error("unsupported primitive: {primitive}")]
    UnsupportedPrimitive { primitive: CompilePrimitive },
    #[error("unsupported accessor traversal: {segment} on {found}")]
    UnsupportedAccessorTraversal {
        segment: &'static str,
        found: &'static str,
    },
    #[error("object field not found: {field:?}")]
    ObjectFieldNotFound { field: SymbolId },
    #[error("list index out of bounds: {index}")]
    ListIndexOutOfBounds { index: u32 },
    #[error("internal invariant violation: {reason}")]
    InternalInvariantViolation { reason: InvariantKind },
    #[error("symbol id out of bounds: {symbol:?}")]
    SymbolOutOfBounds { symbol: SymbolId },
    #[error("list id out of bounds: {list:?}")]
    ListOutOfBounds { list: ListId },
    #[error("object id out of bounds: {object:?}")]
    ObjectOutOfBounds { object: ObjectId },
    #[error("blob id out of bounds: {blob:?}")]
    BlobOutOfBounds { blob: BlobId },
    #[error("iteration limit exceeded: {resource}")]
    IterationLimitExceeded { resource: &'static str },
    #[error("repeat exhausted max attempts: {max}")]
    RepeatExhausted { max: u16 },
    #[error("invalid repeat state: {reason}")]
    InvalidRepeatState { reason: InvariantKind },
    #[error("collect page limit exceeded")]
    CollectPageLimitExceeded,
    #[error("collect item limit exceeded")]
    CollectItemLimitExceeded,
    #[error("collect time limit exceeded")]
    CollectTimeLimitExceeded,
    #[error("together branch limit exceeded: {max}")]
    TogetherBranchLimitExceeded { max: u16 },
    #[error("parallel limit exceeded: {limit}")]
    ParallelLimitExceeded { limit: u16 },
    #[error("capability denied for action {action:?}: required {required:?}, granted {granted:?}")]
    CapabilityDenied {
        action: ActionId,
        required: Capability,
        granted: CapabilitySet,
    },
    #[error("{report}")]
    ActionFailed { report: ActionFailureReport },
    #[error("action resume rejected: {report}")]
    ActionResumeRejected { report: ActionResumeReport },
    #[error("budget exceeded: {budget} limit was {limit}")]
    BudgetExceeded { budget: &'static str, limit: u64 },
    #[error("budget env var parse error: {reason}")]
    BudgetParse { reason: &'static str },
    #[error("collect page order violation: {kind:?} run {run_id:?} slot {collector_slot:?}")]
    CollectPageOrderViolation {
        kind: CollectPageOrderViolationKind,
        run_id: RunId,
        collector_slot: SlotIdx,
        expected_page: ListId,
        observed_page: ListId,
    },
    #[error("collect extra hydration failed: {kind:?} run {run_id:?} slot {collector_slot:?}")]
    CollectExtraHydrationFailed {
        kind: CollectExtraHydrationFailureKind,
        run_id: RunId,
        collector_slot: SlotIdx,
        event_seq: Option<EventSeq>,
    },
    #[error("collect evidence capacity exceeded: run {run_id:?} slot {slot:?} capacity {capacity}")]
    CollectEvidenceCapacityExceeded {
        run_id: RunId,
        slot: SlotIdx,
        capacity: usize,
        len: usize,
        required: &'static str,
    },
    #[error("evidence capacity exceeded: step {step:?} slot {slot:?} capacity {capacity}")]
    EvidenceCapacityExceeded {
        step: StepIdx,
        slot: SlotIdx,
        capacity: usize,
        len: usize,
        required: &'static str,
    },
    #[error("lifecycle storage unavailable: {context}")]
    LifecycleStorageUnavailable {
        code: DiagnosticCode,
        context: String,
        timestamp: UtcTimestamp,
        bead_id: Option<RunId>,
    },
    #[error("lifecycle duplicate request: {context}")]
    LifecycleDuplicateRequest {
        code: DiagnosticCode,
        context: String,
        timestamp: UtcTimestamp,
        bead_id: Option<RunId>,
        command: Option<&'static str>,
    },
    #[error("lifecycle stale request: {context}")]
    LifecycleStaleRequest {
        code: DiagnosticCode,
        context: String,
        timestamp: UtcTimestamp,
        bead_id: Option<RunId>,
        command: Option<&'static str>,
    },
    #[error("lifecycle invalid transition: {context}")]
    LifecycleInvalidTransition {
        code: DiagnosticCode,
        context: String,
        timestamp: UtcTimestamp,
        bead_id: Option<RunId>,
        command: Option<&'static str>,
    },
    #[error("journal write failed: {context}")]
    JournalWriteFailure {
        code: DiagnosticCode,
        context: String,
        timestamp: UtcTimestamp,
        bead_id: Option<RunId>,
    },
    #[error("replay corruption: {context}")]
    ReplayCorruption {
        code: DiagnosticCode,
        context: String,
        timestamp: UtcTimestamp,
        bead_id: Option<RunId>,
    },
    #[error("invalid span: start {start} is greater than end {end}")]
    InvalidSpan { start: u32, end: u32 },
}

impl From<SpanError> for CoreError {
    fn from(err: SpanError) -> Self {
        match err {
            SpanError::StartGreaterThanEnd { start, end } => Self::InvalidSpan { start, end },
        }
    }
}

#[cfg(test)]
#[path = "errors/action_lifecycle_tests.rs"]
mod action_lifecycle_tests;

#[cfg(test)]
#[path = "errors/tests.rs"]
mod tests;
