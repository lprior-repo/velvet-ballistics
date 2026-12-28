#![forbid(unsafe_code)]

use crate::UtcTimestamp;
use crate::action::{ActionFailureReport, ActionResumeReport};
use crate::capability::{Capability, CapabilitySet};
use crate::diagnostic::{DiagnosticCode, HasSymbolicCode, SymbolicCode};
use crate::ids::{
    ActionId, BlobId, ConstIdx, EventSeq, ExprIdx, ListId, ObjectId, RunId, SlotIdx, StepIdx,
    SymbolId,
};
use crate::span::SpanError;
use thiserror::Error;

pub type CoreResult<T> = Result<T, CoreError>;

pub type EngineError = CoreError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CompilePrimitive {
    NotYetImplemented,
    ActionFailedNonRetryable,
    Unknown(&'static str),
}

impl CompilePrimitive {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NotYetImplemented => "not_yet_implemented",
            Self::ActionFailedNonRetryable => "action_failed_non_retryable",
            Self::Unknown(name) => name,
        }
    }
}

impl core::fmt::Display for CompilePrimitive {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl From<&'static str> for CompilePrimitive {
    fn from(name: &'static str) -> Self {
        match name {
            "not_yet_implemented" => Self::NotYetImplemented,
            "action_failed_non_retryable" => Self::ActionFailedNonRetryable,
            other => Self::Unknown(other),
        }
    }
}

#[cfg(kani)]
impl kani::Arbitrary for CompilePrimitive {
    fn any() -> Self {
        match kani::any::<u8>() % 3 {
            0 => Self::NotYetImplemented,
            1 => Self::ActionFailedNonRetryable,
            _ => Self::Unknown("test"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum InvariantKind {
    ParallelInFlightOverflow,
    ParallelInFlightUnderflow,
    TaintSlotsDiverged,
    InvalidStateTransition,
    SlotIndexExceedsRange,
    FrameDimensionMismatch,
    StepCountZero,
    ExecutedCounterOverflow,
    MaxAttemptsCannotBeZero,
    AccessorIndexOutOfBounds,
    AccessorPathIndexOverflow,
    AccessorPathIndexCheckedByLoopBound,
    ExpressionStackPopIndexCheckedByLength,
    ExpressionOpIndexOverflow,
    ExpressionOpIndexCheckedByLoopBound,
    ObjectFieldIndexOverflow,
    ObjectFieldIndexCheckedByLoopBound,
    ListItemIndexOverflow,
    ListItemIndexCheckedByLoopBound,
    ChooseBranchIndexOverflow,
    ChooseBranchIndexCheckedByLoopBound,
    UnknownActionOutcome,
    Unknown(&'static str),
}

impl InvariantKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ParallelInFlightOverflow => "parallel_in_flight overflow",
            Self::ParallelInFlightUnderflow => "parallel_in_flight underflow",
            Self::TaintSlotsDiverged => "taint_slots_diverged",
            Self::InvalidStateTransition => "invalid_state_transition",
            Self::SlotIndexExceedsRange => "slot index exceeds SlotIdx range",
            Self::FrameDimensionMismatch => "frame_dimension_mismatch",
            Self::StepCountZero => "step_count_zero",
            Self::ExecutedCounterOverflow => "executed counter overflow",
            Self::MaxAttemptsCannotBeZero => "max_attempts_cannot_be_zero",
            Self::AccessorIndexOutOfBounds => "accessor index out of bounds",
            Self::AccessorPathIndexOverflow => "accessor path index overflow",
            Self::AccessorPathIndexCheckedByLoopBound => {
                "accessor path index checked by loop bound"
            }
            Self::ExpressionStackPopIndexCheckedByLength => {
                "expression stack pop index checked by length"
            }
            Self::ExpressionOpIndexOverflow => "expression op index overflow",
            Self::ExpressionOpIndexCheckedByLoopBound => {
                "expression op index checked by loop bound"
            }
            Self::ObjectFieldIndexOverflow => "build_object field index overflow",
            Self::ObjectFieldIndexCheckedByLoopBound => {
                "build_object field index checked by loop bound"
            }
            Self::ListItemIndexOverflow => "build_list item index overflow",
            Self::ListItemIndexCheckedByLoopBound => "build_list item index checked by loop bound",
            Self::ChooseBranchIndexOverflow => "choose slot branch index overflow",
            Self::ChooseBranchIndexCheckedByLoopBound => {
                "choose slot branch index checked by loop bound"
            }
            Self::UnknownActionOutcome => "unknown_action_outcome",
            Self::Unknown(reason) => reason,
        }
    }
}

impl core::fmt::Display for InvariantKind {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl From<&'static str> for InvariantKind {
    fn from(reason: &'static str) -> Self {
        match reason {
            "parallel_in_flight overflow" => Self::ParallelInFlightOverflow,
            "parallel_in_flight underflow" => Self::ParallelInFlightUnderflow,
            "taint_slots_diverged" => Self::TaintSlotsDiverged,
            "invalid_state_transition" => Self::InvalidStateTransition,
            "slot index exceeds SlotIdx range" => Self::SlotIndexExceedsRange,
            "frame_dimension_mismatch" => Self::FrameDimensionMismatch,
            "step_count_zero" => Self::StepCountZero,
            "executed counter overflow" => Self::ExecutedCounterOverflow,
            "max_attempts_cannot_be_zero" => Self::MaxAttemptsCannotBeZero,
            "accessor index out of bounds" => Self::AccessorIndexOutOfBounds,
            "accessor path index overflow" => Self::AccessorPathIndexOverflow,
            "accessor path index checked by loop bound" => {
                Self::AccessorPathIndexCheckedByLoopBound
            }
            "expression stack pop index checked by length" => {
                Self::ExpressionStackPopIndexCheckedByLength
            }
            "expression op index overflow" => Self::ExpressionOpIndexOverflow,
            "expression op index checked by loop bound" => {
                Self::ExpressionOpIndexCheckedByLoopBound
            }
            "build_object field index overflow" => Self::ObjectFieldIndexOverflow,
            "build_object field index checked by loop bound" => {
                Self::ObjectFieldIndexCheckedByLoopBound
            }
            "build_list item index overflow" => Self::ListItemIndexOverflow,
            "build_list item index checked by loop bound" => Self::ListItemIndexCheckedByLoopBound,
            "choose slot branch index overflow" => Self::ChooseBranchIndexOverflow,
            "choose slot branch index checked by loop bound" => {
                Self::ChooseBranchIndexCheckedByLoopBound
            }
            "unknown_action_outcome" => Self::UnknownActionOutcome,
            other => Self::Unknown(other),
        }
    }
}

#[cfg(kani)]
impl kani::Arbitrary for InvariantKind {
    fn any() -> Self {
        match kani::any::<u8>() % 4 {
            0 => Self::TaintSlotsDiverged,
            1 => Self::InvalidStateTransition,
            2 => Self::ParallelInFlightOverflow,
            _ => Self::Unknown("test"),
        }
    }
}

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

impl CoreError {
    pub const DIAGNOSTIC_CODE: u16 = 0x1001;
    pub const INVALID_PROGRAM_COUNTER_CODE: DiagnosticCode = DiagnosticCode::new(0x1001);
    pub const MISSING_NEXT_STEP_CODE: DiagnosticCode = DiagnosticCode::new(0x1002);
    pub const SLOT_OUT_OF_BOUNDS_CODE: DiagnosticCode = DiagnosticCode::new(0x1011);
    pub const SLOT_UNINITIALIZED_CODE: DiagnosticCode = DiagnosticCode::new(0x1012);
    pub const EXPR_OUT_OF_BOUNDS_CODE: DiagnosticCode = DiagnosticCode::new(0x1015);
    pub const CONST_OUT_OF_BOUNDS_CODE: DiagnosticCode = DiagnosticCode::new(0x1013);
    pub const TYPE_MISMATCH_CODE: DiagnosticCode = DiagnosticCode::new(0x1101);
    pub const NON_BOOL_CONDITION_CODE: DiagnosticCode = DiagnosticCode::new(0x1104);
    pub const NON_FINITE_NUMBER_CODE: DiagnosticCode = DiagnosticCode::new(0x1102);
    pub const DIVISION_BY_ZERO_CODE: DiagnosticCode = DiagnosticCode::new(0x1103);
    pub const INTEGER_OVERFLOW_CODE: DiagnosticCode = DiagnosticCode::new(0x1105);
    pub const STEP_BUDGET_EXHAUSTED_CODE: DiagnosticCode = DiagnosticCode::new(0x1201);
    pub const STEP_COUNTER_OVERFLOW_CODE: DiagnosticCode = DiagnosticCode::new(0x1202);
    pub const QUEUE_FULL_CODE: DiagnosticCode = DiagnosticCode::new(0x1301);
    pub const RESOURCE_LIMIT_EXCEEDED_CODE: DiagnosticCode = DiagnosticCode::new(0x1302);
    pub const ALLOCATION_FAILED_CODE: DiagnosticCode = DiagnosticCode::new(0x1303);
    pub const EXPRESSION_STACK_OVERFLOW_CODE: DiagnosticCode = DiagnosticCode::new(0x1304);
    pub const MISSING_OUTPUT_SLOT_CODE: DiagnosticCode = DiagnosticCode::new(0x1305);
    pub const STEP_STATE_OUT_OF_BOUNDS_CODE: DiagnosticCode = DiagnosticCode::new(0x1306);
    pub const INVALID_COMPILED_WORKFLOW_CODE: DiagnosticCode = DiagnosticCode::new(0x1307);
    pub const UNSUPPORTED_PRIMITIVE_CODE: DiagnosticCode = DiagnosticCode::new(0x1308);
    pub const INTERNAL_INVARIANT_CODE: DiagnosticCode = DiagnosticCode::new(0x1309);
    pub const UNSUPPORTED_ACCESSOR_TRAVERSAL_CODE: DiagnosticCode = DiagnosticCode::new(0x130A);
    pub const OBJECT_FIELD_NOT_FOUND_CODE: DiagnosticCode = DiagnosticCode::new(0x130C);
    pub const LIST_INDEX_OUT_OF_BOUNDS_CODE: DiagnosticCode = DiagnosticCode::new(0x130D);
    pub const EXPRESSION_STACK_UNDERFLOW_CODE: DiagnosticCode = DiagnosticCode::new(0x130B);
    pub const SYMBOL_OUT_OF_BOUNDS_CODE: DiagnosticCode = DiagnosticCode::new(0x1311);
    pub const LIST_OUT_OF_BOUNDS_CODE: DiagnosticCode = DiagnosticCode::new(0x1312);
    pub const OBJECT_OUT_OF_BOUNDS_CODE: DiagnosticCode = DiagnosticCode::new(0x1313);
    pub const BLOB_OUT_OF_BOUNDS_CODE: DiagnosticCode = DiagnosticCode::new(0x1314);
    pub const ITERATION_LIMIT_EXCEEDED_CODE: DiagnosticCode = DiagnosticCode::new(0x1401);
    pub const REPEAT_EXHAUSTED_CODE: DiagnosticCode = DiagnosticCode::new(0x1402);
    pub const INVALID_REPEAT_STATE_CODE: DiagnosticCode = DiagnosticCode::new(0x140F);
    pub const COLLECT_PAGE_LIMIT_CODE: DiagnosticCode = DiagnosticCode::new(0x1403);
    pub const COLLECT_ITEM_LIMIT_CODE: DiagnosticCode = DiagnosticCode::new(0x1404);
    pub const TOGETHER_BRANCH_LIMIT_CODE: DiagnosticCode = DiagnosticCode::new(0x1405);
    pub const BUDGET_EXCEEDED_CODE: DiagnosticCode = DiagnosticCode::new(0x1406);
    pub const BUDGET_PARSE_CODE: DiagnosticCode = DiagnosticCode::new(0x140A);
    pub const COLLECT_TIME_LIMIT_CODE: DiagnosticCode = DiagnosticCode::new(0x1407);
    pub const PARALLEL_LIMIT_EXCEEDED_CODE: DiagnosticCode = DiagnosticCode::new(0x1408);
    pub const CAPABILITY_DENIED_CODE: DiagnosticCode = DiagnosticCode::new(0x1409);
    pub const ACTION_FAILED_CODE: DiagnosticCode = DiagnosticCode::new(0x1507);
    pub const ACTION_RESUME_REJECTED_CODE: DiagnosticCode = DiagnosticCode::new(0x1508);
    pub const COLLECT_PAGE_ORDER_VIOLATION_CODE: DiagnosticCode = DiagnosticCode::new(0x140B);
    pub const COLLECT_EXTRA_HYDRATION_FAILED_CODE: DiagnosticCode = DiagnosticCode::new(0x140C);
    pub const COLLECT_EVIDENCE_CAPACITY_EXCEEDED_CODE: DiagnosticCode = DiagnosticCode::new(0x140D);
    pub const EVIDENCE_CAPACITY_EXCEEDED_CODE: DiagnosticCode = DiagnosticCode::new(0x140E);
    pub const LIFECYCLE_STORAGE_UNAVAILABLE_CODE: DiagnosticCode = DiagnosticCode::new(0x1501);
    pub const LIFECYCLE_DUPLICATE_REQUEST_CODE: DiagnosticCode = DiagnosticCode::new(0x1502);
    pub const LIFECYCLE_STALE_REQUEST_CODE: DiagnosticCode = DiagnosticCode::new(0x1503);
    pub const LIFECYCLE_INVALID_TRANSITION_CODE: DiagnosticCode = DiagnosticCode::new(0x1504);
    pub const JOURNAL_WRITE_FAILURE_CODE: DiagnosticCode = DiagnosticCode::new(0x1505);
    pub const REPLAY_CORRUPTION_CODE: DiagnosticCode = DiagnosticCode::new(0x1506);
    pub const INVALID_SPAN_CODE: DiagnosticCode = DiagnosticCode::new(0x130E);

    pub const CONST_OUT_OF_BOUNDS_RUNTIME_CODE: &str = "CONST_OUT_OF_BOUNDS";
    pub const INPUT_TYPE_MISMATCH_RUNTIME_CODE: &str = "INPUT_TYPE_MISMATCH";
    pub const MISSING_OUTPUT_SLOT_RUNTIME_CODE: &str = "MISSING_OUTPUT_SLOT";
    pub const STEP_STATE_OUT_OF_BOUNDS_RUNTIME_CODE: &str = "STEP_STATE_OUT_OF_BOUNDS";
    pub const EXPRESSION_STACK_OVERFLOW_RUNTIME_CODE: &str = "EXPRESSION_STACK_OVERFLOW";
    pub const EXPRESSION_STACK_UNDERFLOW_RUNTIME_CODE: &str = "EXPRESSION_STACK_UNDERFLOW";
    pub const INVALID_COMPILED_WORKFLOW_RUNTIME_CODE: &str = "INVALID_COMPILED_WORKFLOW";
    pub const INTERNAL_INVARIANT_VIOLATION_RUNTIME_CODE: &str = "INTERNAL_INVARIANT_VIOLATION";
    pub const UNSUPPORTED_PRIMITIVE_RUNTIME_CODE: &str = "UNSUPPORTED_PRIMITIVE";
    pub const QUEUE_FULL_RUNTIME_CODE: &str = "QUEUE_FULL";
    pub const REPEAT_LIMIT_REACHED_RUNTIME_CODE: &str = "REPEAT_LIMIT_REACHED";
    pub const COLLECT_LIMIT_REACHED_RUNTIME_CODE: &str = "COLLECT_LIMIT_REACHED";
    pub const BUDGET_EXCEEDED_RUNTIME_CODE: &str = "BUDGET_EXCEEDED";
    pub const CAPABILITY_DENIED_RUNTIME_CODE: &str = "CAPABILITY_DENIED";
    pub const ACTION_FAILED_RUNTIME_CODE: &str = "ACTION_FAILED";
    pub const ACTION_RESUME_REJECTED_RUNTIME_CODE: &str = "ACTION_RESUME_REJECTED";

    #[must_use]
    pub const fn diagnostic_code(&self) -> DiagnosticCode {
        match self {
            Self::InvalidProgramCounter { .. } => Self::INVALID_PROGRAM_COUNTER_CODE,
            Self::MissingNextStep { .. } => Self::MISSING_NEXT_STEP_CODE,
            Self::SlotOutOfBounds { .. } => Self::SLOT_OUT_OF_BOUNDS_CODE,
            Self::SlotUninitialized { .. } => Self::SLOT_UNINITIALIZED_CODE,
            Self::ExprOutOfBounds { .. } => Self::EXPR_OUT_OF_BOUNDS_CODE,
            Self::ConstOutOfBounds { .. } => Self::CONST_OUT_OF_BOUNDS_CODE,
            Self::MissingOutputSlot { .. } => Self::MISSING_OUTPUT_SLOT_CODE,
            Self::StepStateOutOfBounds { .. } => Self::STEP_STATE_OUT_OF_BOUNDS_CODE,
            Self::TypeMismatch { .. } => Self::TYPE_MISMATCH_CODE,
            Self::NonBoolCondition { .. } => Self::NON_BOOL_CONDITION_CODE,
            Self::NonFiniteNumber => Self::NON_FINITE_NUMBER_CODE,
            Self::DivisionByZero => Self::DIVISION_BY_ZERO_CODE,
            Self::IntegerOverflow => Self::INTEGER_OVERFLOW_CODE,
            Self::StepBudgetExhausted => Self::STEP_BUDGET_EXHAUSTED_CODE,
            Self::StepCounterOverflow => Self::STEP_COUNTER_OVERFLOW_CODE,
            Self::QueueFull => Self::QUEUE_FULL_CODE,
            Self::ResourceLimitExceeded { .. } => Self::RESOURCE_LIMIT_EXCEEDED_CODE,
            Self::AllocationFailed => Self::ALLOCATION_FAILED_CODE,
            Self::ExpressionStackOverflow { .. } => Self::EXPRESSION_STACK_OVERFLOW_CODE,
            Self::ExpressionStackUnderflow => Self::EXPRESSION_STACK_UNDERFLOW_CODE,
            Self::InvalidCompiledWorkflow { .. } => Self::INVALID_COMPILED_WORKFLOW_CODE,
            Self::UnsupportedPrimitive { .. } => Self::UNSUPPORTED_PRIMITIVE_CODE,
            Self::UnsupportedAccessorTraversal { .. } => Self::UNSUPPORTED_ACCESSOR_TRAVERSAL_CODE,
            Self::ObjectFieldNotFound { .. } => Self::OBJECT_FIELD_NOT_FOUND_CODE,
            Self::ListIndexOutOfBounds { .. } => Self::LIST_INDEX_OUT_OF_BOUNDS_CODE,
            Self::InternalInvariantViolation { .. } => Self::INTERNAL_INVARIANT_CODE,
            Self::SymbolOutOfBounds { .. } => Self::SYMBOL_OUT_OF_BOUNDS_CODE,
            Self::ListOutOfBounds { .. } => Self::LIST_OUT_OF_BOUNDS_CODE,
            Self::ObjectOutOfBounds { .. } => Self::OBJECT_OUT_OF_BOUNDS_CODE,
            Self::BlobOutOfBounds { .. } => Self::BLOB_OUT_OF_BOUNDS_CODE,
            Self::IterationLimitExceeded { .. } => Self::ITERATION_LIMIT_EXCEEDED_CODE,
            Self::RepeatExhausted { .. } => Self::REPEAT_EXHAUSTED_CODE,
            Self::InvalidRepeatState { .. } => Self::INVALID_REPEAT_STATE_CODE,
            Self::CollectPageLimitExceeded => Self::COLLECT_PAGE_LIMIT_CODE,
            Self::CollectItemLimitExceeded => Self::COLLECT_ITEM_LIMIT_CODE,
            Self::CollectTimeLimitExceeded => Self::COLLECT_TIME_LIMIT_CODE,
            Self::TogetherBranchLimitExceeded { .. } => Self::TOGETHER_BRANCH_LIMIT_CODE,
            Self::ParallelLimitExceeded { .. } => Self::PARALLEL_LIMIT_EXCEEDED_CODE,
            Self::CapabilityDenied { .. } => Self::CAPABILITY_DENIED_CODE,
            Self::ActionFailed { .. } => Self::ACTION_FAILED_CODE,
            Self::ActionResumeRejected { .. } => Self::ACTION_RESUME_REJECTED_CODE,
            Self::BudgetExceeded { .. } => Self::BUDGET_EXCEEDED_CODE,
            Self::BudgetParse { .. } => Self::BUDGET_PARSE_CODE,
            Self::CollectPageOrderViolation { .. } => Self::COLLECT_PAGE_ORDER_VIOLATION_CODE,
            Self::CollectExtraHydrationFailed { .. } => Self::COLLECT_EXTRA_HYDRATION_FAILED_CODE,
            Self::CollectEvidenceCapacityExceeded { .. } => {
                Self::COLLECT_EVIDENCE_CAPACITY_EXCEEDED_CODE
            }
            Self::EvidenceCapacityExceeded { .. } => Self::EVIDENCE_CAPACITY_EXCEEDED_CODE,
            Self::LifecycleStorageUnavailable { .. } => Self::LIFECYCLE_STORAGE_UNAVAILABLE_CODE,
            Self::LifecycleDuplicateRequest { .. } => Self::LIFECYCLE_DUPLICATE_REQUEST_CODE,
            Self::LifecycleStaleRequest { .. } => Self::LIFECYCLE_STALE_REQUEST_CODE,
            Self::LifecycleInvalidTransition { .. } => Self::LIFECYCLE_INVALID_TRANSITION_CODE,
            Self::JournalWriteFailure { .. } => Self::JOURNAL_WRITE_FAILURE_CODE,
            Self::ReplayCorruption { .. } => Self::REPLAY_CORRUPTION_CODE,
            Self::InvalidSpan { .. } => Self::INVALID_SPAN_CODE,
        }
    }

    #[must_use]
    pub const fn runtime_code(&self) -> Option<&'static str> {
        match self {
            Self::ConstOutOfBounds { .. } => Some(Self::CONST_OUT_OF_BOUNDS_RUNTIME_CODE),
            Self::TypeMismatch { .. } | Self::NonBoolCondition { .. } => {
                Some(Self::INPUT_TYPE_MISMATCH_RUNTIME_CODE)
            }
            Self::MissingOutputSlot { .. } => Some(Self::MISSING_OUTPUT_SLOT_RUNTIME_CODE),
            Self::StepStateOutOfBounds { .. } => Some(Self::STEP_STATE_OUT_OF_BOUNDS_RUNTIME_CODE),
            Self::ExpressionStackOverflow { .. } => {
                Some(Self::EXPRESSION_STACK_OVERFLOW_RUNTIME_CODE)
            }
            Self::ExpressionStackUnderflow => Some(Self::EXPRESSION_STACK_UNDERFLOW_RUNTIME_CODE),
            Self::InvalidCompiledWorkflow { .. } => {
                Some(Self::INVALID_COMPILED_WORKFLOW_RUNTIME_CODE)
            }
            Self::InternalInvariantViolation { .. } => {
                Some(Self::INTERNAL_INVARIANT_VIOLATION_RUNTIME_CODE)
            }
            Self::UnsupportedPrimitive { .. } => Some(Self::UNSUPPORTED_PRIMITIVE_RUNTIME_CODE),
            Self::QueueFull => Some(Self::QUEUE_FULL_RUNTIME_CODE),
            Self::RepeatExhausted { .. } => Some(Self::REPEAT_LIMIT_REACHED_RUNTIME_CODE),
            Self::CollectPageLimitExceeded
            | Self::CollectItemLimitExceeded
            | Self::CollectTimeLimitExceeded => Some(Self::COLLECT_LIMIT_REACHED_RUNTIME_CODE),
            Self::BudgetExceeded { .. } => Some(Self::BUDGET_EXCEEDED_RUNTIME_CODE),
            Self::CapabilityDenied { .. } => Some(Self::CAPABILITY_DENIED_RUNTIME_CODE),
            Self::ActionFailed { .. } => Some(Self::ACTION_FAILED_RUNTIME_CODE),
            Self::ActionResumeRejected { .. } => Some(Self::ACTION_RESUME_REJECTED_RUNTIME_CODE),
            _ => None,
        }
    }
}

impl HasSymbolicCode for CoreError {
    fn symbolic_code(&self) -> SymbolicCode {
        match self.diagnostic_code().symbolic_code() {
            Some(sc) => sc,
            None => SymbolicCode::INTERNAL_INVARIANT,
        }
    }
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
