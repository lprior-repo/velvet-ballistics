#![forbid(unsafe_code)]

use crate::ValidationError;
use vb_core::diagnostic::CODE_REGISTRY;

// A concrete registry entry is a membership witness. Resolve it once at
// compile time rather than symbolically scanning the entire registry.
const fn registered(expected: &'static str) -> (&'static str, bool) {
    let mut entries = CODE_REGISTRY;
    while let Some((entry, rest)) = entries.split_first() {
        if same_name(entry.symbolic.as_bytes(), expected.as_bytes()) {
            return (expected, true);
        }
        entries = rest;
    }
    (expected, false)
}

const fn same_name(mut left: &[u8], mut right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    while let ([a, tail_a @ ..], [b, tail_b @ ..]) = (left, right) {
        if *a != *b {
            return false;
        }
        left = tail_a;
        right = tail_b;
    }
    true
}

// ValidationError::code dispatches only on the variant. Empty payloads cover
// each branch without constructing an array of every error at once.
#[cfg(kani)]
#[kani::proof]
// Bound byte comparisons, including their final check.
#[kani::unwind(60)]
fn kani_validation_error_code_registered() {
    check_code(kani::any());
}

#[test]
fn all_validation_code_witnesses_match_public_dispatch() {
    for selector in 0..=u8::MAX {
        check_code(selector);
    }
}

fn check_code(selector: u8) {
    let (error, (expected, is_registered)) = match selector {
        0 => (
            ValidationError::DuplicateKey,
            const { registered("DUPLICATE_KEY") },
        ),
        1 => (
            ValidationError::ForbiddenYamlFeature,
            const { registered("FORBIDDEN_YAML_FEATURE") },
        ),
        2 => (
            ValidationError::UnknownTopLevelField,
            const { registered("UNKNOWN_TOP_LEVEL_FIELD") },
        ),
        3 => (
            ValidationError::UnknownStepField,
            const { registered("UNKNOWN_STEP_FIELD") },
        ),
        4 => (
            ValidationError::MissingRequiredField {
                field: String::new(),
            },
            const { registered("MISSING_REQUIRED_FIELD") },
        ),
        5 => (
            ValidationError::InvalidVersion {
                version: String::new(),
            },
            const { registered("INVALID_VERSION") },
        ),
        6 => (
            ValidationError::InvalidId { id: String::new() },
            const { registered("INVALID_ID") },
        ),
        7 => (
            ValidationError::ReservedId { id: String::new() },
            const { registered("RESERVED_ID") },
        ),
        8 => (
            ValidationError::DuplicateId { id: String::new() },
            const { registered("DUPLICATE_ID") },
        ),
        9 => (
            ValidationError::MultipleStepPrimitives,
            const { registered("MULTIPLE_STEP_PRIMITIVES") },
        ),
        10 => (
            ValidationError::MissingStepPrimitive,
            const { registered("MISSING_STEP_PRIMITIVE") },
        ),
        11 => (
            ValidationError::UnknownReference {
                reference: String::new(),
            },
            const { registered("UNKNOWN_REFERENCE") },
        ),
        12 => (
            ValidationError::FutureReference {
                reference: String::new(),
            },
            const { registered("FUTURE_REFERENCE") },
        ),
        13 => (
            ValidationError::SecretNotDeclared {
                secret: String::new(),
            },
            const { registered("SECRET_NOT_DECLARED") },
        ),
        14 => (
            ValidationError::DirectRuntimeReference,
            const { registered("DIRECT_RUNTIME_REFERENCE") },
        ),
        15 => (
            ValidationError::InvalidThenTarget,
            const { registered("INVALID_THEN_TARGET") },
        ),
        16 => (
            ValidationError::ControlFlowCycle,
            const { registered("CONTROL_FLOW_CYCLE") },
        ),
        17 => (
            ValidationError::UnreachableStep {
                step: String::new(),
            },
            const { registered("UNREACHABLE_STEP") },
        ),
        18 => (
            ValidationError::InvalidChoose,
            const { registered("INVALID_CHOOSE") },
        ),
        19 => (
            ValidationError::InvalidForEach,
            const { registered("INVALID_FOR_EACH") },
        ),
        20 => (
            ValidationError::InvalidTogether,
            const { registered("INVALID_TOGETHER") },
        ),
        21 => (
            ValidationError::InvalidCollect,
            const { registered("INVALID_COLLECT") },
        ),
        22 => (
            ValidationError::InvalidReduce,
            const { registered("INVALID_REDUCE") },
        ),
        23 => (
            ValidationError::InvalidRepeat,
            const { registered("INVALID_REPEAT") },
        ),
        24 => (
            ValidationError::InvalidWait,
            const { registered("INVALID_WAIT") },
        ),
        25 => (
            ValidationError::InvalidAsk,
            const { registered("INVALID_ASK") },
        ),
        26 => (
            ValidationError::InvalidFinish,
            const { registered("INVALID_FINISH") },
        ),
        27 => (
            ValidationError::InvalidRetry,
            const { registered("INVALID_RETRY") },
        ),
        28 => (
            ValidationError::InvalidOnError,
            const { registered("INVALID_ON_ERROR") },
        ),
        29 => (
            ValidationError::SecretResultLeak,
            const { registered("SECRET_RESULT_LEAK") },
        ),
        30 => (
            ValidationError::TypeMismatch {
                expected: String::new(),
                found: String::new(),
            },
            const { registered("TYPE_MISMATCH") },
        ),
        31 => (
            ValidationError::PayloadTooLarge,
            const { registered("PAYLOAD_TOO_LARGE") },
        ),
        32 => (
            ValidationError::LimitRequired {
                resource: String::new(),
            },
            const { registered("LIMIT_REQUIRED") },
        ),
        33 => (
            ValidationError::LimitExceeded {
                resource: String::new(),
            },
            const { registered("LIMIT_EXCEEDED") },
        ),
        34 => (
            ValidationError::UnsupportedTrigger {
                trigger: String::new(),
            },
            const { registered("UNSUPPORTED_TRIGGER") },
        ),
        35 => (
            ValidationError::HttpTriggerOutOfCore,
            const { registered("HTTP_TRIGGER_OUT_OF_CORE") },
        ),
        36 => (
            ValidationError::ExpressionStackExceeded {
                declared: 0,
                limit: 0,
            },
            const { registered("EXPRESSION_STACK_EXCEEDED") },
        ),
        37 => (
            ValidationError::ExpressionStackMismatch {
                expr_index: 0,
                declared: 0,
                computed: 0,
            },
            const { registered("EXPRESSION_STACK_MISMATCH") },
        ),
        38 => (
            ValidationError::AccessorSlotOutOfRange {
                accessor_index: 0,
                slot: 0,
                slot_count: 0,
            },
            const { registered("ACCESSOR_SLOT_OUT_OF_RANGE") },
        ),
        39 => (
            ValidationError::AccessorPathInvalid {
                accessor_index: 0,
                segment_index: 0,
            },
            const { registered("ACCESSOR_PATH_INVALID") },
        ),
        40 => (
            ValidationError::AccessorPathTooDeep {
                accessor_index: 0,
                depth: 0,
                max: 0,
            },
            const { registered("ACCESSOR_PATH_TOO_DEEP") },
        ),
        41 => (
            ValidationError::AccessorSymbolOutOfBounds {
                accessor_index: 0,
                segment_index: 0,
                symbol: 0,
                symbols_count: 0,
            },
            const { registered("ACCESSOR_SYMBOL_OUT_OF_BOUNDS") },
        ),
        42 => (
            ValidationError::SlotReferenceOutOfRange {
                slot: 0,
                slot_count: 0,
                context: String::new(),
            },
            const { registered("SLOT_REFERENCE_OUT_OF_RANGE") },
        ),
        43 => (
            ValidationError::LoopBodyStepOutOfRange {
                step: 0,
                node_count: 0,
                source_node: 0,
                label: String::new(),
            },
            const { registered("LOOP_BODY_STEP_OUT_OF_RANGE") },
        ),
        44 => (
            ValidationError::SlotDependencyCycle {
                slot: 0,
                chain: String::new(),
            },
            const { registered("SLOT_DEPENDENCY_CYCLE") },
        ),
        45 => (
            ValidationError::NodeKindConstraintViolation {
                node_index: 0,
                detail: String::new(),
            },
            const { registered("NODE_KIND_CONSTRAINT_VIOLATION") },
        ),
        46 => (
            ValidationError::ActionContractMissing {
                action_id: 0,
                node_index: 0,
            },
            const { registered("ACTION_CONTRACT_MISSING") },
        ),
        47 => (
            ValidationError::ActionContractOrphan { action_id: 0 },
            const { registered("ACTION_CONTRACT_ORPHAN") },
        ),
        48 => (
            ValidationError::CapabilityNameEmpty {
                action_id: 0,
                capability_index: 0,
            },
            const { registered("CAPABILITY_NAME_EMPTY") },
        ),
        49 => (
            ValidationError::CapabilityNameTooLong {
                action_id: 0,
                capability_index: 0,
                len: 0,
                max: 0,
            },
            const { registered("CAPABILITY_NAME_TOO_LONG") },
        ),
        50 => (
            ValidationError::CapabilityNameInvalid {
                action_id: 0,
                capability_index: 0,
                name: String::new(),
            },
            const { registered("CAPABILITY_NAME_INVALID") },
        ),
        51 => (
            ValidationError::CapabilityActionMismatch {
                contract_action_id: 0,
                capability_action_id: 0,
                capability_index: 0,
            },
            const { registered("CAPABILITY_ACTION_MISMATCH") },
        ),
        52 => (
            ValidationError::CapabilityDuplicate {
                action_id: 0,
                first_index: 0,
                duplicate_index: 0,
                name: String::new(),
            },
            const { registered("CAPABILITY_DUPLICATE") },
        ),
        53 => (
            ValidationError::SlotTypeInconsistency { slot: 0 },
            const { registered("SLOT_TYPE_INCONSISTENCY") },
        ),
        54 => (
            ValidationError::NonDeterministicPath {
                from_node: 0,
                to_node: 0,
            },
            const { registered("NON_DETERMINISTIC_PATH") },
        ),
        55 => (
            ValidationError::MissingSchemaVersion,
            const { registered("MISSING_SCHEMA_VERSION") },
        ),
        56 => (
            ValidationError::CueVetFailed {
                file: String::new(),
            },
            const { registered("CUE_VET_FAILED") },
        ),
        _ => (
            ValidationError::VersionMonotonicityBreach {
                file: String::new(),
                expected: String::new(),
                actual: String::new(),
            },
            const { registered("VERSION_MONOTONICITY_BREACH") },
        ),
    };
    let name = error.symbolic_name();
    assert_eq!(name, expected);
    assert!(!name.is_empty());
    assert!(is_registered);
    assert_eq!(error.code().as_str(), expected);
    assert!(vb_core::diagnostic::is_registered_symbolic(name));
    #[cfg(kani)]
    std::mem::forget(error);
}
