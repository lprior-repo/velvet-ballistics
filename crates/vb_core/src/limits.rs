#![forbid(unsafe_code)]

pub const MAX_STEPS_PER_WORKFLOW: usize = 65_535;

pub const MAX_SLOTS_PER_WORKFLOW: usize = 65_535;

pub const MAX_SLOTS_PER_STEP: usize = 256;

pub const MAX_CONSTANTS: usize = 65_535;

pub const MAX_EXPRESSION_DEPTH: usize = 64;

pub const MAX_EXPRESSION_OPS: usize = 256;

pub const MAX_EXPRESSIONS: usize = 4_096;

pub const MAX_ACCESSORS: usize = 8_192;

pub const MAX_EXPRESSION_STACK: u8 = 64;

pub const MAX_EXPRESSION_STACK_USIZE: usize = 64;

pub const MAX_RUN_NAME_LENGTH: usize = 1_024;

pub const MAX_BYTECODE_OPS_PER_EXPRESSION: usize = 256;

pub const MAX_PATH_DEPTH: usize = 16;

pub const MAX_LANGUAGE_NESTING_DEPTH: u8 = 8;

pub const MAX_SLOTS: u16 = u16::MAX;

pub const MAX_LIST_ITEMS_PER_VALUE: usize = 65_535;

pub const MAX_OBJECT_FIELDS_PER_VALUE: usize = 65_535;

pub const MAX_SYMBOL_BYTES_PER_VALUE: usize = 4_096;

pub const MAX_BLOB_BYTES_PER_VALUE: usize = 16_777_216;

pub const MAX_VALUES_PER_RUN: usize = 1_000_000;

/// Nesting depth of a list or object. Recovery refuses a deeper store, so an insert does too.
pub const MAX_VALUE_DEPTH: u32 = 64;

/// References held by all lists and objects of one run. An object field counts twice: its key and its value.
pub const MAX_VALUE_EDGES: u64 = 1_000_000;

/// Memory that the values of one run may hold.
pub const MAX_VALUE_STORE_BYTES: u64 = 25_165_824;

pub const MAX_STEP_BUDGET: u64 = 10_000;

pub const MAX_INPUT_BYTES: u32 = 16_777_216;

pub const MAX_OUTPUT_BYTES: u32 = 16_777_216;

pub const MAX_BLOB_BYTES: u64 = 67_108_864;

pub const MAX_IPC_PAYLOAD_BYTES: u32 = 16_777_216;

/// The shard drives RetryCheck with RetryPolicy::NEVER (one initial attempt).
pub const NO_RETRY_ATTEMPTS: u16 = 1;

pub const MAX_RETRY_ATTEMPTS: u16 = 10;

pub const MAX_FANOUT: u16 = 256;

pub const MAX_COLLECT_ITEMS: u32 = 1_048_576;

pub const MAX_QUEUE_DEPTH: u32 = 1_048_576;

pub const MAX_JOURNAL_BATCH_BYTES: u32 = 16_777_216;

#[cfg(test)]
#[path = "limits/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "limits/proptest_bounds.rs"]
mod proptest_bounds;
