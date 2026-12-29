//! VB-208: the numbers and names below are the public contract, not derived
//! from the implementation. A rollback reports its own number but exposes the
//! primary failure's symbolic and section-17 codes.
use super::{DiagnosticCode, RuntimeError};
use vb_core::action::{
    ActionFailure, ActionFailureCode, ActionFailureReport, ActionResumeRejection,
    ActionResumeReport, ActionTicket, RetryPolicy, compute_action_idempotency_key,
};
use vb_core::capability::{Capability, CapabilitySet};
use vb_core::errors::{
    CollectExtraHydrationFailureKind, CollectPageOrderViolationKind, CompilePrimitive,
    CoreError as C,
};
use vb_core::ids::{
    ActionId, BlobId, ConstIdx, ExprIdx, ListId, ObjectId, RunId, SeqNo, SlotIdx, StepIdx, SymbolId,
};
use vb_core::{HasSymbolicCode, Taint, UtcTimestamp};
use vb_storage::JournalError;

fn check(error: RuntimeError, number: u16, symbol: &str, runtime: Option<&str>) {
    assert_eq!(
        error.diagnostic_code(),
        DiagnosticCode::new(number),
        "{error:?}"
    );
    assert_eq!(error.symbolic_code().as_str(), symbol, "{error:?}");
    assert_eq!(error.runtime_code(), runtime, "{error:?}");
    assert_eq!(
        error.diagnostic_code().symbolic_code(),
        Some(error.symbolic_code())
    );
    let rollback = RuntimeError::rollback_failed("restore", error, RuntimeError::JournalPoisoned);
    assert_eq!(rollback.diagnostic_code(), DiagnosticCode::new(0x2020));
    assert_eq!(rollback.symbolic_code().as_str(), symbol);
    assert_eq!(rollback.runtime_code(), runtime);
}

fn core(source: C, number: u16, symbol: &str, runtime: Option<&str>) {
    assert_eq!(source.symbolic_code().as_str(), symbol);
    check(RuntimeError::from(source), number, symbol, runtime);
}

#[test]
fn execution_and_arena_codes() {
    let step = StepIdx::new(2);
    let slot = SlotIdx::new(1);
    core(
        C::InvalidProgramCounter { step },
        0x1001,
        "INVALID_PROGRAM_COUNTER",
        None,
    );
    core(
        C::MissingNextStep { step },
        0x1002,
        "MISSING_NEXT_STEP",
        None,
    );
    core(
        C::SlotOutOfBounds { slot },
        0x1011,
        "SLOT_OUT_OF_BOUNDS",
        None,
    );
    core(
        C::SlotUninitialized { slot },
        0x1012,
        "SLOT_UNINITIALIZED",
        None,
    );
    core(
        C::ConstOutOfBounds {
            index: ConstIdx::new(1),
        },
        0x1013,
        "CONST_OUT_OF_BOUNDS",
        Some("CONST_OUT_OF_BOUNDS"),
    );
    core(
        C::ExprOutOfBounds {
            expr: ExprIdx::new(1),
        },
        0x1015,
        "EXPR_OUT_OF_BOUNDS",
        None,
    );
    core(
        C::TypeMismatch {
            expected: "bool",
            found: "int",
        },
        0x1101,
        "CORE_TYPE_MISMATCH",
        Some("INPUT_TYPE_MISMATCH"),
    );
    core(C::NonFiniteNumber, 0x1102, "NON_FINITE_NUMBER", None);
    core(C::DivisionByZero, 0x1103, "DIVISION_BY_ZERO", None);
    core(
        C::NonBoolCondition { slot },
        0x1104,
        "NON_BOOL_CONDITION",
        Some("INPUT_TYPE_MISMATCH"),
    );
    core(C::IntegerOverflow, 0x1106, "INTEGER_OVERFLOW", None);
    core(
        C::StepBudgetExhausted,
        0x1201,
        "STEP_BUDGET_EXHAUSTED",
        None,
    );
    core(
        C::StepCounterOverflow,
        0x1202,
        "STEP_COUNTER_OVERFLOW",
        None,
    );
    core(C::QueueFull, 0x1301, "CORE_QUEUE_FULL", Some("QUEUE_FULL"));
    core(
        C::ResourceLimitExceeded { resource: "slots" },
        0x1302,
        "RESOURCE_LIMIT_EXCEEDED",
        None,
    );
    core(C::AllocationFailed, 0x1303, "ALLOCATION_FAILED", None);
    core(
        C::ExpressionStackOverflow { max: 8 },
        0x1304,
        "EXPRESSION_STACK_OVERFLOW",
        Some("EXPRESSION_STACK_OVERFLOW"),
    );
    core(
        C::MissingOutputSlot { step },
        0x1305,
        "MISSING_OUTPUT_SLOT",
        Some("MISSING_OUTPUT_SLOT"),
    );
    core(
        C::StepStateOutOfBounds { step },
        0x1306,
        "STEP_STATE_OUT_OF_BOUNDS",
        Some("STEP_STATE_OUT_OF_BOUNDS"),
    );
    core(
        C::InvalidCompiledWorkflow { reason: "edge" },
        0x1307,
        "INVALID_COMPILED_WORKFLOW_CORE",
        Some("INVALID_COMPILED_WORKFLOW"),
    );
    core(
        C::UnsupportedPrimitive {
            primitive: CompilePrimitive::NotYetImplemented,
        },
        0x1308,
        "UNSUPPORTED_PRIMITIVE",
        Some("UNSUPPORTED_PRIMITIVE"),
    );
    core(
        C::InternalInvariantViolation {
            reason: "state".into(),
        },
        0x1309,
        "INTERNAL_INVARIANT_VIOLATION",
        Some("INTERNAL_INVARIANT_VIOLATION"),
    );
    core(
        C::UnsupportedAccessorTraversal {
            segment: "key",
            found: "int",
        },
        0x130A,
        "UNSUPPORTED_ACCESSOR_TRAVERSAL",
        None,
    );
    core(
        C::ExpressionStackUnderflow,
        0x130B,
        "EXPRESSION_STACK_UNDERFLOW",
        Some("EXPRESSION_STACK_UNDERFLOW"),
    );
    core(
        C::ObjectFieldNotFound {
            field: SymbolId::new(3),
        },
        0x130C,
        "OBJECT_FIELD_NOT_FOUND",
        None,
    );
    core(
        C::ListIndexOutOfBounds { index: 7 },
        0x130D,
        "LIST_INDEX_OUT_OF_BOUNDS",
        None,
    );
    core(
        C::InvalidSpan { start: 8, end: 1 },
        0x130E,
        "INVALID_SPAN",
        None,
    );
    core(
        C::SymbolOutOfBounds {
            symbol: SymbolId::new(7),
        },
        0x1311,
        "SYMBOL_OUT_OF_BOUNDS",
        None,
    );
    core(
        C::ListOutOfBounds {
            list: ListId::new(7),
        },
        0x1312,
        "LIST_OUT_OF_BOUNDS",
        None,
    );
    core(
        C::ObjectOutOfBounds {
            object: ObjectId::new(7),
        },
        0x1313,
        "OBJECT_OUT_OF_BOUNDS",
        None,
    );
    core(
        C::BlobOutOfBounds {
            blob: BlobId::new(7),
        },
        0x1314,
        "BLOB_OUT_OF_BOUNDS",
        None,
    );
}

#[test]
fn limits_and_evidence_codes() {
    let run_id = RunId::new(3);
    let slot = SlotIdx::new(1);
    let action = ActionId::new(3);
    core(
        C::IterationLimitExceeded { resource: "steps" },
        0x1401,
        "ITERATION_LIMIT_EXCEEDED",
        None,
    );
    core(
        C::RepeatExhausted { max: 3 },
        0x1402,
        "REPEAT_EXHAUSTED",
        Some("REPEAT_LIMIT_REACHED"),
    );
    core(
        C::CollectPageLimitExceeded,
        0x1403,
        "COLLECT_PAGE_LIMIT_EXCEEDED",
        Some("COLLECT_LIMIT_REACHED"),
    );
    core(
        C::CollectItemLimitExceeded,
        0x1404,
        "COLLECT_ITEM_LIMIT_EXCEEDED",
        Some("COLLECT_LIMIT_REACHED"),
    );
    core(
        C::TogetherBranchLimitExceeded { max: 2 },
        0x1405,
        "TOGETHER_BRANCH_LIMIT_EXCEEDED",
        None,
    );
    core(
        C::BudgetExceeded {
            budget: "time",
            limit: 9,
        },
        0x1406,
        "BUDGET_EXCEEDED",
        Some("BUDGET_EXCEEDED"),
    );
    core(
        C::CollectTimeLimitExceeded,
        0x1407,
        "COLLECT_TIME_LIMIT_EXCEEDED",
        Some("COLLECT_LIMIT_REACHED"),
    );
    core(
        C::ParallelLimitExceeded { limit: 3 },
        0x1408,
        "PARALLEL_LIMIT_EXCEEDED",
        None,
    );
    core(
        C::CapabilityDenied {
            action,
            required: Capability::new("read".into(), action),
            granted: CapabilitySet::empty(),
        },
        0x1409,
        "CAPABILITY_DENIED",
        Some("CAPABILITY_DENIED"),
    );
    core(
        C::BudgetParse { reason: "unit" },
        0x140A,
        "BUDGET_PARSE",
        None,
    );
    core(
        C::CollectPageOrderViolation {
            kind: CollectPageOrderViolationKind::Duplicate,
            run_id,
            collector_slot: slot,
            expected_page: ListId::new(1),
            observed_page: ListId::new(0),
        },
        0x140B,
        "COLLECT_PAGE_ORDER_VIOLATION",
        None,
    );
    core(
        C::CollectExtraHydrationFailed {
            kind: CollectExtraHydrationFailureKind::DecodeFailed,
            run_id,
            collector_slot: slot,
            event_seq: None,
        },
        0x140C,
        "COLLECT_EXTRA_HYDRATION_FAILED",
        None,
    );
    core(
        C::CollectEvidenceCapacityExceeded {
            run_id,
            slot,
            capacity: 1,
            len: 2,
            required: "page",
        },
        0x140D,
        "COLLECT_EVIDENCE_CAPACITY_EXCEEDED",
        None,
    );
    core(
        C::EvidenceCapacityExceeded {
            step: StepIdx::new(1),
            slot,
            capacity: 1,
            len: 2,
            required: "row",
        },
        0x140E,
        "EVIDENCE_CAPACITY_EXCEEDED",
        None,
    );
    core(
        C::InvalidRepeatState {
            reason: "state".into(),
        },
        0x140F,
        "INVALID_REPEAT_STATE",
        None,
    );
}

#[test]
fn lifecycle_codes_do_not_come_from_payloads() {
    let code = DiagnosticCode::new(0x2008);
    let timestamp = UtcTimestamp::UNIX_EPOCH;
    let bead_id = None;
    let command = Some("resume");
    core(
        C::LifecycleStorageUnavailable {
            code,
            context: String::new(),
            timestamp,
            bead_id,
        },
        0x1501,
        "CORE_LIFECYCLE_STORAGE_UNAVAILABLE",
        None,
    );
    core(
        C::LifecycleDuplicateRequest {
            code,
            context: String::new(),
            timestamp,
            bead_id,
            command,
        },
        0x1502,
        "CORE_LIFECYCLE_DUPLICATE_REQUEST",
        None,
    );
    core(
        C::LifecycleStaleRequest {
            code,
            context: String::new(),
            timestamp,
            bead_id,
            command,
        },
        0x1503,
        "LIFECYCLE_STALE_REQUEST",
        None,
    );
    core(
        C::LifecycleInvalidTransition {
            code,
            context: String::new(),
            timestamp,
            bead_id,
            command,
        },
        0x1504,
        "CORE_LIFECYCLE_INVALID_TRANSITION",
        None,
    );
    core(
        C::JournalWriteFailure {
            code,
            context: String::new(),
            timestamp,
            bead_id,
        },
        0x1505,
        "JOURNAL_WRITE_FAILURE",
        None,
    );
    core(
        C::ReplayCorruption {
            code,
            context: String::new(),
            timestamp,
            bead_id,
        },
        0x1506,
        "REPLAY_CORRUPTION",
        None,
    );
    let step = StepIdx::new(1);
    let action = ActionId::new(3);
    let run = RunId::new(2);
    let seq = SeqNo::new(1);
    let failure = ActionFailure {
        code: ActionFailureCode::Timeout,
        retry_policy: RetryPolicy::Retryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    core(
        C::ActionFailed {
            report: ActionFailureReport::new(step, action, failure),
        },
        0x1507,
        "ACTION_FAILED",
        Some("ACTION_FAILED"),
    );
    let ticket = ActionTicket {
        run,
        step,
        seq,
        action,
        run_attempt: 1,
        attempt: 1,
        idempotency_key: compute_action_idempotency_key(run, 1, seq, action),
        capacity: 1,
        fencing_token: 0,
    };
    core(
        C::ActionResumeRejected {
            report: ActionResumeReport::new(ActionResumeRejection::ActionMismatch, ticket),
        },
        0x1508,
        "ACTION_RESUME_REJECTED",
        Some("ACTION_RESUME_REJECTED"),
    );
}

#[test]
fn record_rejection_is_not_a_storage_failure() {
    check(
        RuntimeError::from_recovery_read(JournalError::PayloadDigestMismatch),
        0x1309,
        "INTERNAL_INVARIANT_VIOLATION",
        None,
    );
    check(
        RuntimeError::from_recovery_read(JournalError::WriteLockPoisoned),
        0x2008,
        "STORAGE_JOURNAL_APPEND_FAILED",
        Some("STORAGE_ERROR"),
    );
    check(
        RuntimeError::QueueFull,
        0x2001,
        "QUEUE_FULL",
        Some("QUEUE_FULL"),
    );
    check(
        RuntimeError::UnsupportedFullRecoveryHydration,
        0x200D,
        "UNSUPPORTED_FULL_RECOVERY_HYDRATION",
        None,
    );
    for error in [
        RuntimeError::InvalidRecoveryHydration,
        RuntimeError::RecoveryNotAvailable,
        RuntimeError::RecoveryCannotResume {
            reason: "no frame".into(),
        },
    ] {
        check(error, 0x200E, "INVALID_RECOVERY_HYDRATION", None);
    }
}
