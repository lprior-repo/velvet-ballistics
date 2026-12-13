#![forbid(unsafe_code)]

use thiserror::Error;

mod symbolic;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ValidationError {
    #[error("DUPLICATE_KEY")]
    DuplicateKey,

    #[error("FORBIDDEN_YAML_FEATURE")]
    ForbiddenYamlFeature,

    #[error("UNKNOWN_TOP_LEVEL_FIELD")]
    UnknownTopLevelField,

    #[error("UNKNOWN_STEP_FIELD")]
    UnknownStepField,

    #[error("MISSING_REQUIRED_FIELD: {field}")]
    MissingRequiredField { field: String },

    #[error("INVALID_VERSION: {version}")]
    InvalidVersion { version: String },

    #[error("INVALID_ID: {id}")]
    InvalidId { id: String },

    #[error("RESERVED_ID: {id}")]
    ReservedId { id: String },

    #[error("DUPLICATE_ID: {id}")]
    DuplicateId { id: String },

    #[error("MULTIPLE_STEP_PRIMITIVES")]
    MultipleStepPrimitives,

    #[error("MISSING_STEP_PRIMITIVE")]
    MissingStepPrimitive,

    #[error("UNKNOWN_REFERENCE: {reference}")]
    UnknownReference { reference: String },

    #[error("FUTURE_REFERENCE: {reference}")]
    FutureReference { reference: String },

    #[error("SECRET_NOT_DECLARED: {secret}")]
    SecretNotDeclared { secret: String },

    #[error("DIRECT_RUNTIME_REFERENCE")]
    DirectRuntimeReference,

    #[error("INVALID_THEN_TARGET")]
    InvalidThenTarget,

    #[error("CONTROL_FLOW_CYCLE")]
    ControlFlowCycle,

    #[error("UNREACHABLE_STEP: {step}")]
    UnreachableStep { step: String },

    #[error("INVALID_CHOOSE")]
    InvalidChoose,

    #[error("INVALID_FOR_EACH")]
    InvalidForEach,

    #[error("INVALID_TOGETHER")]
    InvalidTogether,

    #[error("INVALID_COLLECT")]
    InvalidCollect,

    #[error("INVALID_REDUCE")]
    InvalidReduce,

    #[error("INVALID_REPEAT")]
    InvalidRepeat,

    #[error("INVALID_WAIT")]
    InvalidWait,

    #[error("INVALID_ASK")]
    InvalidAsk,

    #[error("INVALID_FINISH")]
    InvalidFinish,

    #[error("INVALID_RETRY")]
    InvalidRetry,

    #[error("INVALID_ON_ERROR")]
    InvalidOnError,

    #[error("SECRET_RESULT_LEAK")]
    SecretResultLeak,

    #[error("TYPE_MISMATCH: expected {expected}, found {found}")]
    TypeMismatch { expected: String, found: String },

    #[error("PAYLOAD_TOO_LARGE")]
    PayloadTooLarge,

    #[error("LIMIT_REQUIRED: {resource}")]
    LimitRequired { resource: String },

    #[error("LIMIT_EXCEEDED: {resource}")]
    LimitExceeded { resource: String },

    #[error("UNSUPPORTED_TRIGGER: {trigger}")]
    UnsupportedTrigger { trigger: String },

    #[error("HTTP_TRIGGER_OUT_OF_CORE")]
    HttpTriggerOutOfCore,

    #[error("EXPRESSION_STACK_EXCEEDED: declared {declared}, limit {limit}")]
    ExpressionStackExceeded { declared: usize, limit: usize },

    #[error(
        "EXPRESSION_STACK_MISMATCH: expr {expr_index}, declared {declared}, computed {computed}"
    )]
    ExpressionStackMismatch {
        expr_index: usize,
        declared: usize,
        computed: usize,
    },

    #[error(
        "ACCESSOR_SLOT_OUT_OF_RANGE: accessor {accessor_index}, slot {slot}, slot_count {slot_count}"
    )]
    AccessorSlotOutOfRange {
        accessor_index: usize,
        slot: usize,
        slot_count: usize,
    },

    #[error("ACCESSOR_PATH_INVALID: accessor {accessor_index}, segment {segment_index}")]
    AccessorPathInvalid {
        accessor_index: usize,
        segment_index: usize,
    },

    #[error("ACCESSOR_PATH_TOO_DEEP: accessor {accessor_index}, depth {depth}, max {max}")]
    AccessorPathTooDeep {
        accessor_index: usize,
        depth: usize,
        max: usize,
    },

    #[error(
        "ACCESSOR_SYMBOL_OUT_OF_BOUNDS: accessor {accessor_index}, segment {segment_index}, symbol {symbol}, symbols_count {symbols_count}"
    )]
    AccessorSymbolOutOfBounds {
        accessor_index: usize,
        segment_index: usize,
        symbol: u32,
        symbols_count: u32,
    },

    #[error("SLOT_REFERENCE_OUT_OF_RANGE: slot {slot}, slot_count {slot_count}, context {context}")]
    SlotReferenceOutOfRange {
        slot: usize,
        slot_count: usize,
        context: String,
    },

    #[error(
        "LOOP_BODY_STEP_OUT_OF_RANGE: step {step}, node_count {node_count}, source_node {source_node}, label {label}"
    )]
    LoopBodyStepOutOfRange {
        step: usize,
        node_count: usize,
        source_node: usize,
        label: String,
    },

    #[error("SLOT_DEPENDENCY_CYCLE: slot {slot}, chain {chain}")]
    SlotDependencyCycle { slot: usize, chain: String },

    #[error("NODE_KIND_CONSTRAINT: node {node_index}, detail {detail}")]
    NodeKindConstraintViolation { node_index: usize, detail: String },

    #[error(
        "ACTION_CONTRACT_MISSING: action_id {action_id} referenced by Do node {node_index} has no contract"
    )]
    ActionContractMissing { action_id: usize, node_index: usize },

    #[error(
        "ACTION_CONTRACT_ORPHAN: action_id {action_id} in contract has no corresponding Do node"
    )]
    ActionContractOrphan { action_id: usize },

    #[error("CAPABILITY_NAME_EMPTY: action_id {action_id}, capability_index {capability_index}")]
    CapabilityNameEmpty {
        action_id: usize,
        capability_index: usize,
    },

    #[error(
        "CAPABILITY_NAME_TOO_LONG: action_id {action_id}, capability_index {capability_index}, len {len}, max {max}"
    )]
    CapabilityNameTooLong {
        action_id: usize,
        capability_index: usize,
        len: usize,
        max: usize,
    },

    #[error(
        "CAPABILITY_NAME_INVALID: action_id {action_id}, capability_index {capability_index}, name {name}"
    )]
    CapabilityNameInvalid {
        action_id: usize,
        capability_index: usize,
        name: String,
    },

    #[error(
        "CAPABILITY_ACTION_MISMATCH: contract_action_id {contract_action_id}, capability_action_id {capability_action_id}, capability_index {capability_index}"
    )]
    CapabilityActionMismatch {
        contract_action_id: usize,
        capability_action_id: usize,
        capability_index: usize,
    },

    #[error(
        "CAPABILITY_DUPLICATE: action_id {action_id}, first_index {first_index}, duplicate_index {duplicate_index}, name {name}"
    )]
    CapabilityDuplicate {
        action_id: usize,
        first_index: usize,
        duplicate_index: usize,
        name: String,
    },

    #[error("SLOT_TYPE_INCONSISTENCY: slot {slot}, writers have incompatible kinds")]
    SlotTypeInconsistency { slot: usize },

    #[error(
        "NON_DETERMINISTIC_PATH: from node {from_node} to node {to_node} contains no suspension point"
    )]
    NonDeterministicPath { from_node: usize, to_node: usize },

    #[error("MISSING_SCHEMA_VERSION")]
    MissingSchemaVersion,

    #[error("CUE_VET_FAILED: {file}")]
    CueVetFailed { file: String },

    #[error("VERSION_MONOTONICITY_BREACH: {file} expected {expected} got {actual}")]
    VersionMonotonicityBreach {
        file: String,
        expected: String,
        actual: String,
    },
}

pub type ValidationResult<T> = Result<T, ValidationError>;
