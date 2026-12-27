#![forbid(unsafe_code)]

use crate::ValidationError;
use vb_core::diagnostic::is_registered_symbolic;

// ValidationError::code dispatches only on the variant. Empty payloads cover
// each branch without constructing an array of every error at once.
#[kani::proof]
// The last validation code, VERSION_MONOTONICITY_BREACH, is the 59th
// CODE_REGISTRY entry. Include one exit check. Moving any code beyond
// this prefix fails an unwind assertion instead of silently skipping it.
#[kani::unwind(60)]
fn kani_validation_error_code_registered() {
    let (error, expected) = match kani::any::<u8>() {
        0 => (ValidationError::DuplicateKey, "DUPLICATE_KEY"),
        1 => (
            ValidationError::ForbiddenYamlFeature,
            "FORBIDDEN_YAML_FEATURE",
        ),
        2 => (
            ValidationError::UnknownTopLevelField,
            "UNKNOWN_TOP_LEVEL_FIELD",
        ),
        3 => (ValidationError::UnknownStepField, "UNKNOWN_STEP_FIELD"),
        4 => (
            ValidationError::MissingRequiredField {
                field: String::new(),
            },
            "MISSING_REQUIRED_FIELD",
        ),
        5 => (
            ValidationError::InvalidVersion {
                version: String::new(),
            },
            "INVALID_VERSION",
        ),
        6 => (
            ValidationError::InvalidId { id: String::new() },
            "INVALID_ID",
        ),
        7 => (
            ValidationError::ReservedId { id: String::new() },
            "RESERVED_ID",
        ),
        8 => (
            ValidationError::DuplicateId { id: String::new() },
            "DUPLICATE_ID",
        ),
        9 => (
            ValidationError::MultipleStepPrimitives,
            "MULTIPLE_STEP_PRIMITIVES",
        ),
        10 => (
            ValidationError::MissingStepPrimitive,
            "MISSING_STEP_PRIMITIVE",
        ),
        11 => (
            ValidationError::UnknownReference {
                reference: String::new(),
            },
            "UNKNOWN_REFERENCE",
        ),
        12 => (
            ValidationError::FutureReference {
                reference: String::new(),
            },
            "FUTURE_REFERENCE",
        ),
        13 => (
            ValidationError::SecretNotDeclared {
                secret: String::new(),
            },
            "SECRET_NOT_DECLARED",
        ),
        14 => (
            ValidationError::DirectRuntimeReference,
            "DIRECT_RUNTIME_REFERENCE",
        ),
        15 => (ValidationError::InvalidThenTarget, "INVALID_THEN_TARGET"),
        16 => (ValidationError::ControlFlowCycle, "CONTROL_FLOW_CYCLE"),
        17 => (
            ValidationError::UnreachableStep {
                step: String::new(),
            },
            "UNREACHABLE_STEP",
        ),
        18 => (ValidationError::InvalidChoose, "INVALID_CHOOSE"),
        19 => (ValidationError::InvalidForEach, "INVALID_FOR_EACH"),
        20 => (ValidationError::InvalidTogether, "INVALID_TOGETHER"),
        21 => (ValidationError::InvalidCollect, "INVALID_COLLECT"),
        22 => (ValidationError::InvalidReduce, "INVALID_REDUCE"),
        23 => (ValidationError::InvalidRepeat, "INVALID_REPEAT"),
        24 => (ValidationError::InvalidWait, "INVALID_WAIT"),
        25 => (ValidationError::InvalidAsk, "INVALID_ASK"),
        26 => (ValidationError::InvalidFinish, "INVALID_FINISH"),
        27 => (ValidationError::InvalidRetry, "INVALID_RETRY"),
        28 => (ValidationError::InvalidOnError, "INVALID_ON_ERROR"),
        29 => (ValidationError::SecretResultLeak, "SECRET_RESULT_LEAK"),
        30 => (
            ValidationError::TypeMismatch {
                expected: String::new(),
                found: String::new(),
            },
            "TYPE_MISMATCH",
        ),
        31 => (ValidationError::PayloadTooLarge, "PAYLOAD_TOO_LARGE"),
        32 => (
            ValidationError::LimitRequired {
                resource: String::new(),
            },
            "LIMIT_REQUIRED",
        ),
        33 => (
            ValidationError::LimitExceeded {
                resource: String::new(),
            },
            "LIMIT_EXCEEDED",
        ),
        34 => (
            ValidationError::UnsupportedTrigger {
                trigger: String::new(),
            },
            "UNSUPPORTED_TRIGGER",
        ),
        35 => (
            ValidationError::HttpTriggerOutOfCore,
            "HTTP_TRIGGER_OUT_OF_CORE",
        ),
        36 => (
            ValidationError::ExpressionStackExceeded {
                declared: 0,
                limit: 0,
            },
            "EXPRESSION_STACK_EXCEEDED",
        ),
        37 => (
            ValidationError::ExpressionStackMismatch {
                expr_index: 0,
                declared: 0,
                computed: 0,
            },
            "EXPRESSION_STACK_MISMATCH",
        ),
        38 => (
            ValidationError::AccessorSlotOutOfRange {
                accessor_index: 0,
                slot: 0,
                slot_count: 0,
            },
            "ACCESSOR_SLOT_OUT_OF_RANGE",
        ),
        39 => (
            ValidationError::AccessorPathInvalid {
                accessor_index: 0,
                segment_index: 0,
            },
            "ACCESSOR_PATH_INVALID",
        ),
        40 => (
            ValidationError::AccessorPathTooDeep {
                accessor_index: 0,
                depth: 0,
                max: 0,
            },
            "ACCESSOR_PATH_TOO_DEEP",
        ),
        41 => (
            ValidationError::AccessorSymbolOutOfBounds {
                accessor_index: 0,
                segment_index: 0,
                symbol: 0,
                symbols_count: 0,
            },
            "ACCESSOR_SYMBOL_OUT_OF_BOUNDS",
        ),
        42 => (
            ValidationError::SlotReferenceOutOfRange {
                slot: 0,
                slot_count: 0,
                context: String::new(),
            },
            "SLOT_REFERENCE_OUT_OF_RANGE",
        ),
        43 => (
            ValidationError::LoopBodyStepOutOfRange {
                step: 0,
                node_count: 0,
                source_node: 0,
                label: String::new(),
            },
            "LOOP_BODY_STEP_OUT_OF_RANGE",
        ),
        44 => (
            ValidationError::SlotDependencyCycle {
                slot: 0,
                chain: String::new(),
            },
            "SLOT_DEPENDENCY_CYCLE",
        ),
        45 => (
            ValidationError::NodeKindConstraintViolation {
                node_index: 0,
                detail: String::new(),
            },
            "NODE_KIND_CONSTRAINT_VIOLATION",
        ),
        46 => (
            ValidationError::ActionContractMissing {
                action_id: 0,
                node_index: 0,
            },
            "ACTION_CONTRACT_MISSING",
        ),
        47 => (
            ValidationError::ActionContractOrphan { action_id: 0 },
            "ACTION_CONTRACT_ORPHAN",
        ),
        48 => (
            ValidationError::CapabilityNameEmpty {
                action_id: 0,
                capability_index: 0,
            },
            "CAPABILITY_NAME_EMPTY",
        ),
        49 => (
            ValidationError::CapabilityNameTooLong {
                action_id: 0,
                capability_index: 0,
                len: 0,
                max: 0,
            },
            "CAPABILITY_NAME_TOO_LONG",
        ),
        50 => (
            ValidationError::CapabilityNameInvalid {
                action_id: 0,
                capability_index: 0,
                name: String::new(),
            },
            "CAPABILITY_NAME_INVALID",
        ),
        51 => (
            ValidationError::CapabilityActionMismatch {
                contract_action_id: 0,
                capability_action_id: 0,
                capability_index: 0,
            },
            "CAPABILITY_ACTION_MISMATCH",
        ),
        52 => (
            ValidationError::CapabilityDuplicate {
                action_id: 0,
                first_index: 0,
                duplicate_index: 0,
                name: String::new(),
            },
            "CAPABILITY_DUPLICATE",
        ),
        53 => (
            ValidationError::SlotTypeInconsistency { slot: 0 },
            "SLOT_TYPE_INCONSISTENCY",
        ),
        54 => (
            ValidationError::NonDeterministicPath {
                from_node: 0,
                to_node: 0,
            },
            "NON_DETERMINISTIC_PATH",
        ),
        55 => (
            ValidationError::MissingSchemaVersion,
            "MISSING_SCHEMA_VERSION",
        ),
        56 => (
            ValidationError::CueVetFailed {
                file: String::new(),
            },
            "CUE_VET_FAILED",
        ),
        _ => (
            ValidationError::VersionMonotonicityBreach {
                file: String::new(),
                expected: String::new(),
                actual: String::new(),
            },
            "VERSION_MONOTONICITY_BREACH",
        ),
    };
    let name = error.code().as_str();
    assert_eq!(name, expected);
    assert!(!name.is_empty());
    assert!(is_registered_symbolic(name));
}
