#![forbid(unsafe_code)]

use crate::span::Span;
use core::fmt;
use core::str::FromStr;
use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CodeCategory {
    Schema,
    Reference,
    ControlFlow,
    TypeTaint,
    Gate,
    ContractDiscovery,
    Compilation,
    WorkflowIr,
    Expression,
    Accessor,
    Lowering,
    Storage,
    Runtime,
    Ipc,
    Lifecycle,
    RuntimeBoundary,
    Internal,
}

impl CodeCategory {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            CodeCategory::Schema => "SCHEMA",
            CodeCategory::Reference => "REFERENCE",
            CodeCategory::ControlFlow => "CONTROL_FLOW",
            CodeCategory::TypeTaint => "TYPE_TAINT",
            CodeCategory::Gate => "GATE",
            CodeCategory::ContractDiscovery => "CONTRACT_DISCOVERY",
            CodeCategory::Compilation => "COMPILATION",
            CodeCategory::WorkflowIr => "WORKFLOW_IR",
            CodeCategory::Expression => "EXPRESSION",
            CodeCategory::Accessor => "ACCESSOR",
            CodeCategory::Lowering => "LOWERING",
            CodeCategory::Storage => "STORAGE",
            CodeCategory::Runtime => "RUNTIME",
            CodeCategory::Ipc => "IPC",
            CodeCategory::Lifecycle => "LIFECYCLE",
            CodeCategory::RuntimeBoundary => "RUNTIME_BOUNDARY",
            CodeCategory::Internal => "INTERNAL",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodeEntry {
    pub symbolic: &'static str,
    pub numeric: u16,
    pub category: CodeCategory,
    pub deprecated: bool,
}

const fn active_code_entry(
    symbolic: &'static str,
    numeric: u16,
    category: CodeCategory,
) -> CodeEntry {
    CodeEntry {
        symbolic,
        numeric,
        category,
        deprecated: false,
    }
}

pub const CODE_REGISTRY: &[CodeEntry] = &[
    active_code_entry("DUPLICATE_KEY", 0x0101, CodeCategory::Schema),
    active_code_entry("FORBIDDEN_YAML_FEATURE", 0x0102, CodeCategory::Schema),
    active_code_entry("UNKNOWN_TOP_LEVEL_FIELD", 0x0103, CodeCategory::Schema),
    active_code_entry("UNKNOWN_STEP_FIELD", 0x0104, CodeCategory::Schema),
    active_code_entry("MISSING_REQUIRED_FIELD", 0x0105, CodeCategory::Schema),
    active_code_entry("INVALID_VERSION", 0x0106, CodeCategory::Schema),
    active_code_entry("INVALID_ID", 0x0107, CodeCategory::Schema),
    active_code_entry("RESERVED_ID", 0x0108, CodeCategory::Schema),
    active_code_entry("DUPLICATE_ID", 0x0109, CodeCategory::Schema),
    active_code_entry("MULTIPLE_STEP_PRIMITIVES", 0x010A, CodeCategory::Schema),
    active_code_entry("MISSING_STEP_PRIMITIVE", 0x010B, CodeCategory::Schema),
    active_code_entry("UNKNOWN_REFERENCE", 0x0201, CodeCategory::Reference),
    active_code_entry("FUTURE_REFERENCE", 0x0202, CodeCategory::Reference),
    active_code_entry("SECRET_NOT_DECLARED", 0x0203, CodeCategory::Reference),
    active_code_entry("DIRECT_RUNTIME_REFERENCE", 0x0204, CodeCategory::Reference),
    active_code_entry(
        "POSSIBLY_SKIPPED_REFERENCE",
        0x0205,
        CodeCategory::Reference,
    ),
    active_code_entry("INVALID_THEN_TARGET", 0x0301, CodeCategory::ControlFlow),
    active_code_entry("CONTROL_FLOW_CYCLE", 0x0302, CodeCategory::ControlFlow),
    active_code_entry("UNREACHABLE_STEP", 0x0303, CodeCategory::ControlFlow),
    active_code_entry("INVALID_CHOOSE", 0x0304, CodeCategory::ControlFlow),
    active_code_entry("INVALID_FOR_EACH", 0x0305, CodeCategory::ControlFlow),
    active_code_entry("INVALID_TOGETHER", 0x0306, CodeCategory::ControlFlow),
    active_code_entry("INVALID_COLLECT", 0x0307, CodeCategory::ControlFlow),
    active_code_entry("INVALID_REDUCE", 0x0308, CodeCategory::ControlFlow),
    active_code_entry("INVALID_REPEAT", 0x0309, CodeCategory::ControlFlow),
    active_code_entry("INVALID_WAIT", 0x0401, CodeCategory::TypeTaint),
    active_code_entry("INVALID_ASK", 0x0402, CodeCategory::TypeTaint),
    active_code_entry("INVALID_FINISH", 0x0403, CodeCategory::TypeTaint),
    active_code_entry("INVALID_RETRY", 0x0404, CodeCategory::TypeTaint),
    active_code_entry("INVALID_ON_ERROR", 0x0405, CodeCategory::TypeTaint),
    active_code_entry("SECRET_RESULT_LEAK", 0x0406, CodeCategory::TypeTaint),
    active_code_entry("TYPE_MISMATCH", 0x0407, CodeCategory::TypeTaint),
    active_code_entry("PAYLOAD_TOO_LARGE", 0x0408, CodeCategory::TypeTaint),
    active_code_entry("LIMIT_REQUIRED", 0x0409, CodeCategory::TypeTaint),
    active_code_entry("LIMIT_EXCEEDED", 0x040A, CodeCategory::TypeTaint),
    active_code_entry("UNSUPPORTED_TRIGGER", 0x040B, CodeCategory::TypeTaint),
    active_code_entry("HTTP_TRIGGER_OUT_OF_CORE", 0x040C, CodeCategory::TypeTaint),
    active_code_entry("EXPRESSION_STACK_EXCEEDED", 0x0501, CodeCategory::Gate),
    active_code_entry("EXPRESSION_STACK_MISMATCH", 0x0502, CodeCategory::Gate),
    active_code_entry("ACCESSOR_SLOT_OUT_OF_RANGE", 0x0503, CodeCategory::Gate),
    active_code_entry("ACCESSOR_PATH_INVALID", 0x0504, CodeCategory::Gate),
    active_code_entry("SLOT_REFERENCE_OUT_OF_RANGE", 0x0505, CodeCategory::Gate),
    active_code_entry("LOOP_BODY_STEP_OUT_OF_RANGE", 0x0506, CodeCategory::Gate),
    active_code_entry("SLOT_DEPENDENCY_CYCLE", 0x0507, CodeCategory::Gate),
    active_code_entry("NODE_KIND_CONSTRAINT_VIOLATION", 0x0508, CodeCategory::Gate),
    active_code_entry("ACTION_CONTRACT_MISSING", 0x0509, CodeCategory::Gate),
    active_code_entry("ACTION_CONTRACT_ORPHAN", 0x050A, CodeCategory::Gate),
    active_code_entry("SLOT_TYPE_INCONSISTENCY", 0x050B, CodeCategory::Gate),
    active_code_entry("NON_DETERMINISTIC_PATH", 0x050C, CodeCategory::Gate),
    active_code_entry("CAPABILITY_NAME_EMPTY", 0x050D, CodeCategory::Gate),
    active_code_entry("CAPABILITY_NAME_TOO_LONG", 0x050E, CodeCategory::Gate),
    active_code_entry("CAPABILITY_NAME_INVALID", 0x050F, CodeCategory::Gate),
    active_code_entry("CAPABILITY_ACTION_MISMATCH", 0x0510, CodeCategory::Gate),
    active_code_entry("CAPABILITY_DUPLICATE", 0x0511, CodeCategory::Gate),
    active_code_entry("ACCESSOR_PATH_TOO_DEEP", 0x0512, CodeCategory::Gate),
    active_code_entry("ACCESSOR_SYMBOL_OUT_OF_BOUNDS", 0x0513, CodeCategory::Gate),
    active_code_entry(
        "MISSING_SCHEMA_VERSION",
        0x0601,
        CodeCategory::ContractDiscovery,
    ),
    active_code_entry("CUE_VET_FAILED", 0x0602, CodeCategory::ContractDiscovery),
    active_code_entry(
        "VERSION_MONOTONICITY_BREACH",
        0x0603,
        CodeCategory::ContractDiscovery,
    ),
    active_code_entry("INVALID_PROGRAM_COUNTER", 0x1001, CodeCategory::Compilation),
    active_code_entry("MISSING_NEXT_STEP", 0x1002, CodeCategory::Compilation),
    active_code_entry(
        "UNKNOWN_INPUT_SCHEMA_FIELD",
        0x1003,
        CodeCategory::Compilation,
    ),
    active_code_entry(
        "UNSUPPORTED_TOP_LEVEL_DECLARATION",
        0x1004,
        CodeCategory::Compilation,
    ),
    active_code_entry("UNKNOWN_OUTPUT_NAME", 0x1005, CodeCategory::Compilation),
    active_code_entry(
        "UNSUPPORTED_ACCESSOR_REFERENCE",
        0x1006,
        CodeCategory::Compilation,
    ),
    active_code_entry("SLOT_OUT_OF_BOUNDS", 0x1011, CodeCategory::Compilation),
    active_code_entry("SLOT_UNINITIALIZED", 0x1012, CodeCategory::Compilation),
    active_code_entry("CONST_OUT_OF_BOUNDS", 0x1013, CodeCategory::Compilation),
    active_code_entry("IDEMPOTENCY_VIOLATION", 0x1014, CodeCategory::Compilation),
    active_code_entry("EXPR_OUT_OF_BOUNDS", 0x1015, CodeCategory::Compilation),
    active_code_entry("CORE_TYPE_MISMATCH", 0x1101, CodeCategory::WorkflowIr),
    active_code_entry("NON_FINITE_NUMBER", 0x1102, CodeCategory::WorkflowIr),
    active_code_entry("DIVISION_BY_ZERO", 0x1103, CodeCategory::WorkflowIr),
    active_code_entry("NON_BOOL_CONDITION", 0x1104, CodeCategory::WorkflowIr),
    active_code_entry(
        "INVALID_COMPILED_WORKFLOW",
        0x1105,
        CodeCategory::WorkflowIr,
    ),
    active_code_entry("INVALID_EXPRESSION", 0x1203, CodeCategory::Expression),
    active_code_entry(
        "ACCESSOR_CONST_OUT_OF_BOUNDS",
        0x1315,
        CodeCategory::Accessor,
    ),
    active_code_entry("QUEUE_FULL", 0x2001, CodeCategory::Storage),
    active_code_entry("RUN_NOT_FOUND", 0x2002, CodeCategory::Storage),
    active_code_entry(
        "ACTIVE_RUN_CAPACITY_EXCEEDED",
        0x2003,
        CodeCategory::Storage,
    ),
    active_code_entry("RUN_ALREADY_EXISTS", 0x2004, CodeCategory::Storage),
    active_code_entry("UNSUPPORTED_OPERATION", 0x2005, CodeCategory::Storage),
    active_code_entry("SHUTDOWN_IN_PROGRESS", 0x2006, CodeCategory::Storage),
    active_code_entry("JOURNAL_POISONED", 0x2007, CodeCategory::Storage),
    active_code_entry(
        "STORAGE_JOURNAL_APPEND_FAILED",
        0x2008,
        CodeCategory::Storage,
    ),
    active_code_entry(
        "UNSUPPORTED_ASYNC_STRICT_ACK",
        0x2009,
        CodeCategory::Storage,
    ),
    active_code_entry("FRAME_POOL_UNAVAILABLE", 0x200A, CodeCategory::Storage),
    active_code_entry("INVALID_ACTION_COMPLETION", 0x200B, CodeCategory::Storage),
    active_code_entry("INVALID_TIMER_FIRE", 0x200C, CodeCategory::Storage),
    active_code_entry(
        "UNSUPPORTED_FULL_RECOVERY_HYDRATION",
        0x200D,
        CodeCategory::Storage,
    ),
    active_code_entry("INVALID_RECOVERY_HYDRATION", 0x200E, CodeCategory::Storage),
    active_code_entry(
        "COMMAND_QUEUE_CAPACITY_EXCEEDED",
        0x200F,
        CodeCategory::Storage,
    ),
    active_code_entry("ACTIVE_RUN_CAPACITY_ZERO", 0x2010, CodeCategory::Storage),
    active_code_entry(
        "ADMISSION_ARTIFACT_NOT_FOUND",
        0x2011,
        CodeCategory::Storage,
    ),
    active_code_entry("ADMISSION_CAPABILITY_DENIED", 0x2012, CodeCategory::Storage),
    active_code_entry("ENCODE_FAILED", 0x2013, CodeCategory::Storage),
    active_code_entry("ADMISSION_ARTIFACT_INVALID", 0x2014, CodeCategory::Storage),
    active_code_entry(
        "ADMISSION_HEADER_PERSISTENCE_FAILED",
        0x2015,
        CodeCategory::Storage,
    ),
    active_code_entry("SECRET_RESULT_NOT_ALLOWED", 0x2016, CodeCategory::Storage),
    active_code_entry("IPC_PAYLOAD_SIZE_EXCEEDED", 0x2017, CodeCategory::Storage),
    active_code_entry(
        "ADMISSION_ARTIFACT_DIGEST_MISMATCH",
        0x2018,
        CodeCategory::Storage,
    ),
    active_code_entry("ADMISSION_ARTIFACT_STALE", 0x2019, CodeCategory::Storage),
    active_code_entry("ADMISSION_DIGEST_MISMATCH", 0x201A, CodeCategory::Storage),
    active_code_entry("ENGINE_DRIVE_FAILED", 0x201B, CodeCategory::Storage),
    active_code_entry("SHARD_NOT_FOUND", 0x201C, CodeCategory::Storage),
    active_code_entry("MIGRATE_SELF", 0x201D, CodeCategory::Storage),
    active_code_entry("JOURNAL_FULL", 0x201E, CodeCategory::Storage),
    active_code_entry(
        "ADMISSION_CAPABILITY_COUNT_MISMATCH",
        0x201F,
        CodeCategory::Storage,
    ),
    active_code_entry("ROLLBACK_FAILED", 0x2020, CodeCategory::Storage),
    active_code_entry(
        "ADMISSION_ACTION_REGISTRY_MISMATCH",
        0x2021,
        CodeCategory::Storage,
    ),
    active_code_entry(
        "ADMISSION_ACTION_ABI_DIGEST_MISMATCH",
        0x2022,
        CodeCategory::Storage,
    ),
    active_code_entry(
        "RETRY_BLOCKED_ON_UNDRAINED_JOURNAL",
        0x2023,
        CodeCategory::Storage,
    ),
    active_code_entry(
        "PER_RUN_QUEUE_DEPTH_EXCEEDED",
        0x2024,
        CodeCategory::Storage,
    ),
    active_code_entry("COMPAT_GATE_BLOCKED", 0x2025, CodeCategory::Storage),
    active_code_entry("SECRET_UNAVAILABLE", 0x2026, CodeCategory::Storage),
    active_code_entry("OPEN_GATE_CAPACITY_EXCEEDED", 0x2027, CodeCategory::Storage),
    active_code_entry("OPEN_GATE_CAPACITY_ZERO", 0x2028, CodeCategory::Storage),
    active_code_entry(
        "INTROSPECTION_EPOCH_EXHAUSTED",
        0x2029,
        CodeCategory::Storage,
    ),
    active_code_entry("SHARD_ALLOCATION_FAILED", 0x202A, CodeCategory::Storage),
    active_code_entry("TRACE_CAPACITY_OVERFLOW", 0x202B, CodeCategory::Storage),
    active_code_entry("STORAGE_UNAVAILABLE", 0x2070, CodeCategory::Storage),
    active_code_entry("STORAGE_CORRUPTION", 0x2071, CodeCategory::Storage),
    active_code_entry("STORAGE_IO", 0x2072, CodeCategory::Storage),
    active_code_entry("STORAGE_ENCODING", 0x2073, CodeCategory::Storage),
    active_code_entry("STORAGE_DECODING", 0x2074, CodeCategory::Storage),
    active_code_entry("STORAGE_CHECKPOINT", 0x2075, CodeCategory::Storage),
    active_code_entry("STORAGE_SNAPSHOT", 0x2076, CodeCategory::Storage),
    active_code_entry("STORAGE_PAGE_OVERFLOW", 0x2077, CodeCategory::Storage),
    active_code_entry("STORAGE_KEYSPACE_MANIFEST", 0x2078, CodeCategory::Storage),
    active_code_entry("STORAGE_BLOB_LIMIT", 0x2079, CodeCategory::Storage),
    active_code_entry("STORAGE_WRITE_BUDGET", 0x207A, CodeCategory::Storage),
    active_code_entry("STORAGE_READ_BUDGET", 0x207B, CodeCategory::Storage),
    active_code_entry("STORAGE_COMPACTION_FAILED", 0x207C, CodeCategory::Storage),
    active_code_entry("STORAGE_SEALED", 0x207D, CodeCategory::Storage),
    active_code_entry("IPC_QUEUE_FULL", 0x3001, CodeCategory::Runtime),
    active_code_entry("IPC_DISCONNECTED", 0x3002, CodeCategory::Runtime),
    active_code_entry(
        "IPC_INGRESS_PAYLOAD_TOO_LARGE",
        0x3003,
        CodeCategory::Runtime,
    ),
    active_code_entry("IPC_INVALID_MAGIC", 0x3004, CodeCategory::Runtime),
    active_code_entry("IPC_UNSUPPORTED_VERSION", 0x3005, CodeCategory::Runtime),
    active_code_entry("IPC_UNKNOWN_COMMAND", 0x3006, CodeCategory::Runtime),
    active_code_entry("IPC_RESERVED_NON_ZERO", 0x3007, CodeCategory::Runtime),
    active_code_entry("IPC_PAYLOAD_LENGTH_MISMATCH", 0x3008, CodeCategory::Runtime),
    active_code_entry("IPC_HEADER_ENCODE_FAILED", 0x3009, CodeCategory::Runtime),
    active_code_entry("IPC_HEADER_DECODE_FAILED", 0x300A, CodeCategory::Runtime),
    active_code_entry(
        "IPC_PAYLOAD_LENGTH_OUT_OF_RANGE",
        0x300B,
        CodeCategory::Runtime,
    ),
    active_code_entry("IPC_PAYLOAD_ENCODE_FAILED", 0x300C, CodeCategory::Runtime),
    active_code_entry("IPC_PAYLOAD_DECODE_FAILED", 0x300D, CodeCategory::Runtime),
    active_code_entry("IPC_RESPONSE_DECODE_FAILED", 0x300E, CodeCategory::Runtime),
    active_code_entry("RUNTIME_TIMEOUT", 0x300F, CodeCategory::Runtime),
    active_code_entry("RUNTIME_BUDGET_EXHAUSTED", 0x3010, CodeCategory::Runtime),
    active_code_entry("RUNTIME_CYCLE_LIMIT", 0x3011, CodeCategory::Runtime),
    active_code_entry("RUNTIME_ACTION_DISPATCH", 0x3012, CodeCategory::Runtime),
    active_code_entry("RUNTIME_ACTION_TIMEOUT", 0x3013, CodeCategory::Runtime),
    active_code_entry("RUNTIME_SIGNAL_INVALID", 0x3014, CodeCategory::Runtime),
    active_code_entry("RUNTIME_QUEUE_OVERFLOW", 0x3015, CodeCategory::Runtime),
    active_code_entry("RUNTIME_JOURNAL_BATCH", 0x3016, CodeCategory::Runtime),
    active_code_entry("RUNTIME_TICK_OVERFLOW", 0x3017, CodeCategory::Runtime),
    active_code_entry("RUNTIME_STEP_LIMIT", 0x3018, CodeCategory::Runtime),
    active_code_entry("RUNTIME_TRACE_OVERFLOW", 0x3019, CodeCategory::Runtime),
    active_code_entry("RUNTIME_CAPACITY_EXCEEDED", 0x301A, CodeCategory::Runtime),
    active_code_entry("RUNTIME_INVALID_STATE", 0x301B, CodeCategory::Runtime),
    active_code_entry("IPC_PAYLOAD_TOO_LARGE", 0x3201, CodeCategory::Ipc),
    active_code_entry("IPC_DECODE_FAILED", 0x3202, CodeCategory::Ipc),
    active_code_entry("IPC_ENCODE_FAILED", 0x3203, CodeCategory::Ipc),
    active_code_entry("IPC_CHANNEL_CLOSED", 0x3204, CodeCategory::Ipc),
    active_code_entry("IPC_CHANNEL_FULL", 0x3205, CodeCategory::Ipc),
    active_code_entry("IPC_CONNECTION_REFUSED", 0x3206, CodeCategory::Ipc),
    active_code_entry("IPC_TIMEOUT", 0x3207, CodeCategory::Ipc),
    active_code_entry("IPC_PROTOCOL_VIOLATION", 0x3208, CodeCategory::Ipc),
    active_code_entry("IPC_AUTH_FAILED", 0x3209, CodeCategory::Ipc),
    active_code_entry("IPC_RESOURCE_UNAVAILABLE", 0x320A, CodeCategory::Ipc),
    active_code_entry(
        "LIFECYCLE_STORAGE_UNAVAILABLE",
        0x3301,
        CodeCategory::Lifecycle,
    ),
    active_code_entry(
        "LIFECYCLE_DUPLICATE_REQUEST",
        0x3302,
        CodeCategory::Lifecycle,
    ),
    active_code_entry(
        "LIFECYCLE_INVALID_TRANSITION",
        0x3303,
        CodeCategory::Lifecycle,
    ),
    active_code_entry("LIFECYCLE_STALE_BEAD", 0x3304, CodeCategory::Lifecycle),
    active_code_entry("JOURNAL_FJALL", 0x4001, CodeCategory::RuntimeBoundary),
    active_code_entry("JOURNAL_ENCODE", 0x4002, CodeCategory::RuntimeBoundary),
    active_code_entry(
        "JOURNAL_KEY_CAPACITY",
        0x4003,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "JOURNAL_DUPLICATE_EVENT",
        0x4004,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "JOURNAL_WRITE_LOCK_POISONED",
        0x4005,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "JOURNAL_QUEUE_CAPACITY",
        0x4006,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry("JOURNAL_QUEUE_FULL", 0x4007, CodeCategory::RuntimeBoundary),
    active_code_entry(
        "JOURNAL_BATCH_BYTES_EXCEEDED",
        0x402F,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "MALFORMED_KEYSPACE_ROW",
        0x4030,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "JOURNAL_DUPLICATE_STAGED_KEY",
        0x4031,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "ARTIFACT_POSTCARD_ENCODE_FAILED",
        0x4032,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry("INVALID_CONFIG", 0x4033, CodeCategory::RuntimeBoundary),
    active_code_entry(
        "UNSUPPORTED_READ_ONLY",
        0x4034,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "REPLAY_KEY_PAYLOAD_MISMATCH",
        0x4040,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "REPLAY_ENVELOPE_SEQUENCE_MISMATCH",
        0x4041,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "EMERGENCY_DENY_UNSUPPORTED_VERSION",
        0x4042,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "EMERGENCY_DENY_MALFORMED",
        0x4043,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "APPEND_BEFORE_RETAINED_BASELINE",
        0x4044,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry("NO_DURABLE_SNAPSHOT", 0x4101, CodeCategory::RuntimeBoundary),
    active_code_entry("INCOMPLETE_TRIM", 0x4102, CodeCategory::RuntimeBoundary),
    active_code_entry(
        "RETENTION_POLICY_BLOCKS",
        0x4103,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "DESTRUCTIVE_TRIM_DISABLED",
        0x4104,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "VERIFICATION_WARNING_SCHEMA_MISMATCH",
        0x5001,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry("JOURNAL_WRONG_RUN", 0x4008, CodeCategory::RuntimeBoundary),
    active_code_entry(
        "JOURNAL_SEQUENCE_GAP",
        0x4009,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "JOURNAL_SEQUENCE_OVERFLOW",
        0x400A,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry("JOURNAL_BAD_MAGIC", 0x400B, CodeCategory::RuntimeBoundary),
    active_code_entry(
        "JOURNAL_UNSUPPORTED_SCHEMA",
        0x400C,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "JOURNAL_MIGRATION_REQUIRED",
        0x400D,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "JOURNAL_UNKNOWN_RECORD_KIND",
        0x400E,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "JOURNAL_FAMILY_MISMATCH",
        0x400F,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "JOURNAL_HEADER_LENGTH_MISMATCH",
        0x4010,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "JOURNAL_PAYLOAD_TOO_LARGE",
        0x4011,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "JOURNAL_HEADER_CHECKSUM",
        0x4012,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "JOURNAL_PAYLOAD_DIGEST_MISMATCH",
        0x4013,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "JOURNAL_UNEXPECTED_EOF",
        0x4014,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "JOURNAL_POSTCARD_DECODE",
        0x4015,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "JOURNAL_QUEUE_SHUTDOWN",
        0x4016,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "JOURNAL_ARTIFACT_MALFORMED",
        0x4017,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "JOURNAL_ARTIFACT_CHECKSUM",
        0x4018,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "JOURNAL_INVALID_GATE_COUNT",
        0x401C,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "JOURNAL_MISSING_PROOF_FLAG",
        0x401D,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "JOURNAL_ARTIFACT_NOT_FOUND",
        0x4019,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "JOURNAL_PROCESS_LOCK_HELD",
        0x401A,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "JOURNAL_PROCESS_LOCK_IO",
        0x401B,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "JOURNAL_TOO_MANY_EVENTS",
        0x401E,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "JOURNAL_REPLAY_ALLOC_FAIL",
        0x401F,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "JOURNAL_INVALID_EVENT",
        0x4020,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "JOURNAL_SEQ_MISMATCH",
        0x4021,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "JOURNAL_CHECKPOINT_MISMATCH",
        0x4022,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "JOURNAL_PAGE_ORDER_VIOLATION",
        0x4023,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "JOURNAL_EXTRA_HYDRATION_FAIL",
        0x4024,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "JOURNAL_EVIDENCE_OVERFLOW",
        0x4025,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "JOURNAL_SLOT_NOT_WRITABLE",
        0x4026,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "JOURNAL_DUPLICATE_ACTION",
        0x4027,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry(
        "JOURNAL_UNKNOWN_ACTION",
        0x4028,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry("JOURNAL_STALE_EVENT", 0x4029, CodeCategory::RuntimeBoundary),
    active_code_entry("JOURNAL_EVENT_ORDER", 0x402A, CodeCategory::RuntimeBoundary),
    active_code_entry(
        "JOURNAL_BATCH_OVERFLOW",
        0x402B,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry("JOURNAL_CLOCK_DRIFT", 0x402C, CodeCategory::RuntimeBoundary),
    active_code_entry(
        "JOURNAL_BUFFER_OVERFLOW",
        0x402D,
        CodeCategory::RuntimeBoundary,
    ),
    active_code_entry("JOURNAL_SLOT_SEALED", 0x402E, CodeCategory::RuntimeBoundary),
    active_code_entry(
        "ACTION_RESULT_AUDIT_MISMATCH",
        0x3020,
        CodeCategory::Runtime,
    ),
    active_code_entry("ACTION_TYPE_CONSTRAINT_FAIL", 0x3021, CodeCategory::Runtime),
    active_code_entry("ACTION_CIRCUIT_BREAKER_OPEN", 0x3022, CodeCategory::Runtime),
    active_code_entry("IPC_INVALID_COMMAND_FLAGS", 0x3023, CodeCategory::Runtime),
    active_code_entry("IPC_RESERVED_BITS_SET", 0x3024, CodeCategory::Runtime),
    active_code_entry("STEP_BUDGET_EXHAUSTED", 0x1201, CodeCategory::Expression),
    active_code_entry("STEP_COUNTER_OVERFLOW", 0x1202, CodeCategory::Expression),
    active_code_entry("CORE_QUEUE_FULL", 0x1301, CodeCategory::Accessor),
    active_code_entry("RESOURCE_LIMIT_EXCEEDED", 0x1302, CodeCategory::Accessor),
    active_code_entry("ALLOCATION_FAILED", 0x1303, CodeCategory::Accessor),
    active_code_entry("EXPRESSION_STACK_OVERFLOW", 0x1304, CodeCategory::Accessor),
    active_code_entry("MISSING_OUTPUT_SLOT", 0x1305, CodeCategory::Accessor),
    active_code_entry("STEP_STATE_OUT_OF_BOUNDS", 0x1306, CodeCategory::Accessor),
    active_code_entry(
        "INVALID_COMPILED_WORKFLOW_CORE",
        0x1307,
        CodeCategory::Accessor,
    ),
    active_code_entry("UNSUPPORTED_PRIMITIVE", 0x1308, CodeCategory::Accessor),
    active_code_entry(
        "UNSUPPORTED_ACCESSOR_TRAVERSAL",
        0x130A,
        CodeCategory::Accessor,
    ),
    active_code_entry("EXPRESSION_STACK_UNDERFLOW", 0x130B, CodeCategory::Accessor),
    active_code_entry("OBJECT_FIELD_NOT_FOUND", 0x130C, CodeCategory::Accessor),
    active_code_entry("LIST_INDEX_OUT_OF_BOUNDS", 0x130D, CodeCategory::Accessor),
    active_code_entry("INVALID_SPAN", 0x130E, CodeCategory::Accessor),
    active_code_entry("SYMBOL_OUT_OF_BOUNDS", 0x1311, CodeCategory::Accessor),
    active_code_entry("LIST_OUT_OF_BOUNDS", 0x1312, CodeCategory::Accessor),
    active_code_entry("OBJECT_OUT_OF_BOUNDS", 0x1313, CodeCategory::Accessor),
    active_code_entry("BLOB_OUT_OF_BOUNDS", 0x1314, CodeCategory::Accessor),
    active_code_entry("ITERATION_LIMIT_EXCEEDED", 0x1401, CodeCategory::Lowering),
    active_code_entry("REPEAT_EXHAUSTED", 0x1402, CodeCategory::Lowering),
    active_code_entry(
        "COLLECT_PAGE_LIMIT_EXCEEDED",
        0x1403,
        CodeCategory::Lowering,
    ),
    active_code_entry(
        "COLLECT_ITEM_LIMIT_EXCEEDED",
        0x1404,
        CodeCategory::Lowering,
    ),
    active_code_entry(
        "TOGETHER_BRANCH_LIMIT_EXCEEDED",
        0x1405,
        CodeCategory::Lowering,
    ),
    active_code_entry("BUDGET_EXCEEDED", 0x1406, CodeCategory::Lowering),
    active_code_entry(
        "COLLECT_TIME_LIMIT_EXCEEDED",
        0x1407,
        CodeCategory::Lowering,
    ),
    active_code_entry("PARALLEL_LIMIT_EXCEEDED", 0x1408, CodeCategory::Lowering),
    active_code_entry("CAPABILITY_DENIED", 0x1409, CodeCategory::Lowering),
    active_code_entry("BUDGET_PARSE", 0x140A, CodeCategory::Lowering),
    active_code_entry(
        "COLLECT_PAGE_ORDER_VIOLATION",
        0x140B,
        CodeCategory::Lowering,
    ),
    active_code_entry(
        "COLLECT_EXTRA_HYDRATION_FAILED",
        0x140C,
        CodeCategory::Lowering,
    ),
    active_code_entry(
        "COLLECT_EVIDENCE_CAPACITY_EXCEEDED",
        0x140D,
        CodeCategory::Lowering,
    ),
    active_code_entry("EVIDENCE_CAPACITY_EXCEEDED", 0x140E, CodeCategory::Lowering),
    active_code_entry("INVALID_REPEAT_STATE", 0x140F, CodeCategory::Lowering),
    active_code_entry(
        "CORE_LIFECYCLE_STORAGE_UNAVAILABLE",
        0x1501,
        CodeCategory::Lifecycle,
    ),
    active_code_entry(
        "CORE_LIFECYCLE_DUPLICATE_REQUEST",
        0x1502,
        CodeCategory::Lifecycle,
    ),
    active_code_entry("LIFECYCLE_STALE_REQUEST", 0x1503, CodeCategory::Lifecycle),
    active_code_entry(
        "CORE_LIFECYCLE_INVALID_TRANSITION",
        0x1504,
        CodeCategory::Lifecycle,
    ),
    active_code_entry("JOURNAL_WRITE_FAILURE", 0x1505, CodeCategory::Lifecycle),
    active_code_entry("REPLAY_CORRUPTION", 0x1506, CodeCategory::Lifecycle),
    active_code_entry("ACTION_FAILED", 0x1507, CodeCategory::Lifecycle),
    active_code_entry("ACTION_RESUME_REJECTED", 0x1508, CodeCategory::Lifecycle),
    active_code_entry(
        "INTERNAL_INVARIANT_VIOLATION",
        0x1309,
        CodeCategory::Internal,
    ),
];

#[must_use]
pub const fn symbolic_to_numeric(symbolic: &str) -> Option<u16> {
    let mut entries = CODE_REGISTRY;
    while let [entry, rest @ ..] = entries {
        if same_name(entry.symbolic, symbolic) {
            return Some(entry.numeric);
        }
        entries = rest;
    }
    None
}

const fn same_name(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut left = a.as_bytes();
    let mut right = b.as_bytes();
    while let ([x, xs @ ..], [y, ys @ ..]) = (left, right) {
        if *x != *y {
            return false;
        }
        left = xs;
        right = ys;
    }
    true
}

#[must_use]
pub const fn numeric_to_symbolic(numeric: u16) -> Option<&'static str> {
    match numeric_entry(numeric) {
        Some(entry) => Some(entry.symbolic),
        None => None,
    }
}

const fn numeric_entry(numeric: u16) -> Option<&'static CodeEntry> {
    let mut entries = CODE_REGISTRY;
    while let [entry, rest @ ..] = entries {
        if entry.numeric == numeric {
            return Some(entry);
        }
        entries = rest;
    }
    None
}

#[must_use]
pub const fn numeric_to_symbolic_code(numeric: u16) -> Option<SymbolicCode> {
    match numeric_to_symbolic(numeric) {
        Some(name) => Some(SymbolicCode(name)),
        None => None,
    }
}

#[must_use]
pub const fn is_registered_symbolic(name: &str) -> bool {
    symbolic_to_numeric(name).is_some()
}

#[must_use]
pub const fn is_registered_numeric(code: u16) -> bool {
    numeric_to_symbolic(code).is_some()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct SymbolicCode(&'static str);

impl SymbolicCode {
    pub const INTERNAL_INVARIANT: Self = Self("INTERNAL_INVARIANT_VIOLATION");
    pub const MISSING_REQUIRED_FIELD: Self = Self("MISSING_REQUIRED_FIELD");

    #[must_use]
    pub const fn from_static(s: &'static str) -> Option<Self> {
        if is_registered_symbolic(s) {
            Some(Self(s))
        } else {
            None
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        self.0
    }

    #[must_use]
    pub const fn numeric_code(self) -> Option<u16> {
        symbolic_to_numeric(self.0)
    }

    #[must_use]
    pub const fn as_diagnostic_code(self) -> Option<DiagnosticCode> {
        match self.numeric_code() {
            Some(raw) => Some(DiagnosticCode::new(raw)),
            None => None,
        }
    }

    #[must_use]
    pub fn category(self) -> Option<CodeCategory> {
        self.numeric_code().map(category_from_numeric)
    }
}

impl fmt::Display for SymbolicCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self.0, formatter)
    }
}

impl FromStr for SymbolicCode {
    type Err = SymbolicCodeParseError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        for entry in CODE_REGISTRY {
            if entry.symbolic == input {
                return Ok(SymbolicCode(entry.symbolic));
            }
        }
        Err(SymbolicCodeParseError {
            name: Box::<str>::from(input),
        })
    }
}

impl SymbolicCode {
    // Resolve borrowed wire input to its canonical static spelling. The
    // serializer and visitor must agree even when the input is not static.
    pub(crate) const fn from_wire_name(value: &str) -> Option<Self> {
        let mut entries = CODE_REGISTRY;
        while let [entry, tail @ ..] = entries {
            if same_name(entry.symbolic, value) {
                return Some(Self(entry.symbolic));
            }
            entries = tail;
        }
        None
    }
}

impl Serialize for SymbolicCode {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.as_str().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for SymbolicCode {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct SymbolicCodeVisitor;

        impl<'de> Visitor<'de> for SymbolicCodeVisitor {
            type Value = SymbolicCode;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a registered symbolic diagnostic code")
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<SymbolicCode, E> {
                SymbolicCode::from_wire_name(value)
                    .ok_or_else(|| E::invalid_value(serde::de::Unexpected::Str(value), &self))
            }
        }

        deserializer.deserialize_str(SymbolicCodeVisitor)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
#[error("unknown symbolic diagnostic code: {name}")]
pub struct SymbolicCodeParseError {
    pub name: Box<str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(transparent)]
pub struct DiagnosticCode(u16);

impl DiagnosticCode {
    #[must_use]
    pub const fn new(code: u16) -> Self {
        Self(code)
    }

    #[must_use]
    pub const fn code(self) -> u16 {
        self.0
    }

    #[must_use]
    pub const fn symbolic_code(self) -> Option<SymbolicCode> {
        numeric_to_symbolic_code(self.0)
    }

    #[must_use]
    pub const fn category(self) -> Option<CodeCategory> {
        if !is_supported_code(self.0) {
            return None;
        }
        Some(category_from_numeric(self.0))
    }
}

impl fmt::Display for DiagnosticCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "E{:04X}", self.0)
    }
}

impl FromStr for DiagnosticCode {
    type Err = DiagnosticCodeParseError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        let mut chars = input.chars();
        if chars.next() != Some('E') {
            return Err(DiagnosticCodeParseError::InvalidFormat);
        }

        let first = parse_hex_digit(chars.next())?;
        let second = parse_hex_digit(chars.next())?;
        let third = parse_hex_digit(chars.next())?;
        let fourth = parse_hex_digit(chars.next())?;
        if chars.next().is_some() {
            return Err(DiagnosticCodeParseError::InvalidFormat);
        }

        let code = pack_digits(first, second, third, fourth)?;
        if is_supported_code(code) {
            Ok(Self::new(code))
        } else {
            Err(DiagnosticCodeParseError::UnsupportedCode)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum DiagnosticCodeParseError {
    #[error("diagnostic code must use format E0101")]
    InvalidFormat,
    #[error("diagnostic code is outside the supported ranges")]
    UnsupportedCode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum Severity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub code: SymbolicCode,
    pub numeric_code: DiagnosticCode,
    pub message: Box<str>,
    pub severity: Severity,
    pub span: Span,
    pub source_file: Option<Box<str>>,
}

impl Diagnostic {
    pub(crate) const fn codes(code: SymbolicCode) -> (SymbolicCode, DiagnosticCode) {
        let numeric = match code.as_diagnostic_code() {
            Some(nc) => nc,
            None => DiagnosticCode::new(0x1309),
        };
        (code, numeric)
    }

    #[must_use]
    pub fn new(
        code: SymbolicCode,
        message: Box<str>,
        severity: Severity,
        span: Span,
        source_file: Option<Box<str>>,
    ) -> Self {
        let (code, numeric_code) = Self::codes(code);
        Self {
            code,
            numeric_code,
            message,
            severity,
            source_file,
            span,
        }
    }

    #[must_use]
    pub fn from_numeric(
        code: DiagnosticCode,
        message: Box<str>,
        severity: Severity,
        span: Span,
        source_file: Option<Box<str>>,
    ) -> Option<Self> {
        let symbolic = code.symbolic_code()?;
        Some(Self {
            code: symbolic,
            numeric_code: code,
            message,
            severity,
            source_file,
            span,
        })
    }
}

pub trait HasSymbolicCode {
    #[must_use]
    fn symbolic_code(&self) -> SymbolicCode;
}

#[must_use]
pub const fn category_from_numeric(numeric: u16) -> CodeCategory {
    if let Some(entry) = numeric_entry(numeric) {
        return entry.category;
    }
    let [high_byte, _] = numeric.to_be_bytes();
    match high_byte {
        0x01 => CodeCategory::Schema,
        0x02 => CodeCategory::Reference,
        0x03 => CodeCategory::ControlFlow,
        0x04 => CodeCategory::TypeTaint,
        0x05 => CodeCategory::Gate,
        0x06 => CodeCategory::ContractDiscovery,
        0x10 => CodeCategory::Compilation,
        0x11 => CodeCategory::WorkflowIr,
        0x12 => CodeCategory::Expression,
        0x13 => CodeCategory::Accessor,
        0x14 => CodeCategory::Lowering,
        0x15 => CodeCategory::Lifecycle,
        0x20 => CodeCategory::Storage,
        0x30 => CodeCategory::Runtime,
        0x32 => CodeCategory::Ipc,
        0x33 => CodeCategory::Lifecycle,
        0x40 | 0x41 | 0x50 => CodeCategory::RuntimeBoundary,
        _ => CodeCategory::Internal,
    }
}

fn parse_hex_digit(value: Option<char>) -> Result<u16, DiagnosticCodeParseError> {
    let Some(character) = value else {
        return Err(DiagnosticCodeParseError::InvalidFormat);
    };
    let Some(digit) = character.to_digit(16) else {
        return Err(DiagnosticCodeParseError::InvalidFormat);
    };
    u16::try_from(digit).map_err(|_| DiagnosticCodeParseError::InvalidFormat)
}

fn pack_digits(
    first: u16,
    second: u16,
    third: u16,
    fourth: u16,
) -> Result<u16, DiagnosticCodeParseError> {
    let first_shifted = first
        .checked_shl(12)
        .ok_or(DiagnosticCodeParseError::InvalidFormat)?;
    let second_shifted = second
        .checked_shl(8)
        .ok_or(DiagnosticCodeParseError::InvalidFormat)?;
    let third_shifted = third
        .checked_shl(4)
        .ok_or(DiagnosticCodeParseError::InvalidFormat)?;
    first_shifted
        .checked_add(second_shifted)
        .and_then(|prefix| prefix.checked_add(third_shifted))
        .and_then(|prefix| prefix.checked_add(fourth))
        .ok_or(DiagnosticCodeParseError::InvalidFormat)
}

#[must_use]
pub(crate) const fn is_supported_code(code: u16) -> bool {
    is_registered_numeric(code)
}

#[cfg(test)]
#[path = "diagnostic/tests_and_verification.rs"]
mod tests_and_verification;
