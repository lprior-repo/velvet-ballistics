#![forbid(unsafe_code)]

pub const KEYSPACE_WORKFLOW_SOURCE: &str = "workflow_source";
pub const KEYSPACE_COMPILED_IR: &str = "compiled_ir";
pub const KEYSPACE_RUN_HEADER: &str = "run_header";
pub const KEYSPACE_RUN_INPUTS: &str = "run_inputs";
pub const MAX_RUN_INPUT_BYTES: u32 = 1_048_576;
pub const KEYSPACE_RUN_EVENT: &str = "run_event";
pub const KEYSPACE_RUN_SNAPSHOT: &str = "run_snapshot";
pub const KEYSPACE_RUN_CHECKPOINT: &str = "run_checkpoint";
pub const KEYSPACE_BLOB: &str = "blob";
pub const KEYSPACE_INDEX_STATUS: &str = "index_status";
pub const KEYSPACE_INDEX_WORKFLOW: &str = "index_workflow";
pub const KEYSPACE_INDEX_ACTION: &str = "index_action";
pub const KEYSPACE_EMERGENCY_DENY: &str = "emergency_deny";
pub const KEYSPACE_ARTIFACT_ACCEPTANCE: &str = "artifact_acceptance";

pub const PREFIX_WORKFLOW_SOURCE: u8 = 0x01;
pub const PREFIX_COMPILED_IR: u8 = 0x02;
pub const PREFIX_RUN_HEADER: u8 = 0x10;
pub const PREFIX_RUN_EVENT: u8 = 0x11;
pub const PREFIX_RUN_SNAPSHOT: u8 = 0x12;
pub const PREFIX_RUN_CHECKPOINT: u8 = 0x13;
pub const PREFIX_BLOB: u8 = 0x20;
pub const PREFIX_INDEX_STATUS: u8 = 0x30;
pub const PREFIX_INDEX_WORKFLOW: u8 = 0x31;
pub const PREFIX_INDEX_ACTION: u8 = 0x32;

pub const MIN_OTHER_STATUS_BYTE: u8 = 3;

pub const RECORD_HEADER_LEN: u32 = 60;
pub const CURRENT_SCHEMA_VERSION: u16 = 1;
pub const MAGIC_COMPILED_ARTIFACT: u32 = 0x5642_4952;
pub const MAGIC_JOURNAL_EVENT: u32 = 0x5642_4A45;
pub const MAGIC_SNAPSHOT: u32 = 0x5642_534E;
pub const MAGIC_BLOB: u32 = 0x5642_424C;
pub const MAGIC_IPC_FRAME: u32 = 0x5642_4C54;
pub const MAGIC_WORKFLOW_SOURCE: u32 = 0x5642_5352;
pub const MAGIC_INDEX_RECORD: u32 = 0x5642_4958;

pub(crate) const JOURNAL_KEY_BYTES: usize = 17;
pub(crate) const DIGEST_KEY_BYTES: usize = 33;
pub(crate) const RUN_ONLY_KEY_BYTES: usize = 9;
pub(crate) const INDEX_STATUS_KEY_BYTES: usize = 18;
pub(crate) const INDEX_WORKFLOW_KEY_BYTES: usize = 13;
pub(crate) const INDEX_ACTION_KEY_BYTES: usize = 13;
pub(crate) const _RUN_EVENT_PREFIX_BYTES: usize = 9;
pub const DIGEST_BYTES: usize = 32;
pub const RECORD_HEADER_BYTES: usize = 60;
pub const CRC_OFFSET: usize = 56;
pub const MAX_JOURNAL_EVENT_PAYLOAD_BYTES: u32 = 1_048_576;
pub const MAX_JOURNAL_EVENT_RECORD_BYTES: u32 =
    RECORD_HEADER_LEN.saturating_add(MAX_JOURNAL_EVENT_PAYLOAD_BYTES);
pub const MAX_WORKFLOW_SOURCE_BYTES: u32 = 1_048_576;
pub const MAX_COMPILED_IR_BYTES: u32 = 16_777_216;
pub const MAX_RUN_HEADER_BYTES: u32 = 65_536;
pub const MAX_SNAPSHOT_BYTES: u32 = 67_108_864;
pub const MAX_CHECKPOINT_BYTES: u32 = 1_048_576;
pub const MAX_BLOB_BYTES: u32 = 67_108_864;
pub const MAX_INDEX_RECORD_BYTES: u32 = 1_024;
pub const MAX_BATCH_COUNT: usize = 10_000;
/// The most events one run may have. A start and a replay read 65,536 rows of a run, and
/// its header is one of them.
pub const MAX_RUN_EVENTS: u64 = 65_535;
const _PAYLOAD_LEN_CONVERSION_MAX: u32 = 4_294_967_295;
