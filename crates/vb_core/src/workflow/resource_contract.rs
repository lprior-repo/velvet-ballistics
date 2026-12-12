#![forbid(unsafe_code)]

use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceContract {
    pub max_steps: u16,
    pub max_slots: u16,
    pub max_constants: u16,
    pub max_accessors: u16,
    pub max_expressions: u16,
    pub max_expr_stack: u8,
    pub max_step_budget_per_tick: u64,
    pub max_transitions_per_tick: u64,
    pub max_input_bytes: u32,
    pub max_output_bytes: u32,
    pub max_blob_bytes: u64,
    pub max_ipc_payload_bytes: u32,
    pub max_retry_attempts: u16,
    pub max_fanout: u16,
    pub max_collect_items: u32,
    pub max_queue_depth: u32,
    pub max_journal_batch_bytes: u32,
    pub allows_secret_results: SecretResultPolicy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContractResource {
    Steps,
    Slots,
    Constants,
    Accessors,
    Expressions,
    ExprStack,
    StepBudgetPerTick,
    TransitionsPerTick,
    InputBytes,
    OutputBytes,
    BlobBytes,
    IpcPayloadBytes,
    RetryAttempts,
    Fanout,
    CollectItems,
    QueueDepth,
    JournalBatchBytes,
    BranchCount,
    LoopRegions,
    ListItems,
    ObjectFields,
}

impl ContractResource {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Steps => "max_steps",
            Self::Slots => "max_slots",
            Self::Constants => "max_constants",
            Self::Accessors => "max_accessors",
            Self::Expressions => "max_expressions",
            Self::ExprStack => "max_expr_stack",
            Self::StepBudgetPerTick => "max_step_budget_per_tick",
            Self::TransitionsPerTick => "max_transitions_per_tick",
            Self::InputBytes => "max_input_bytes",
            Self::OutputBytes => "max_output_bytes",
            Self::BlobBytes => "max_blob_bytes",
            Self::IpcPayloadBytes => "max_ipc_payload_bytes",
            Self::RetryAttempts => "max_retry_attempts",
            Self::Fanout => "max_fanout",
            Self::CollectItems => "max_collect_items",
            Self::QueueDepth => "max_queue_depth",
            Self::JournalBatchBytes => "max_journal_batch_bytes",
            Self::BranchCount => "branch_count",
            Self::LoopRegions => "loop_regions",
            Self::ListItems => "list_items",
            Self::ObjectFields => "object_fields",
        }
    }
}

impl core::fmt::Display for ContractResource {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecretResultPolicy {
    Allow,
    Deny,
}

impl SecretResultPolicy {
    #[must_use]
    pub const fn allows(self) -> bool {
        match self {
            Self::Allow => true,
            Self::Deny => false,
        }
    }
}

impl Serialize for SecretResultPolicy {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_bool(self.allows())
    }
}

impl<'de> Deserialize<'de> for SecretResultPolicy {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let allowed = bool::deserialize(deserializer)?;
        Ok(if allowed { Self::Allow } else { Self::Deny })
    }
}

#[cfg(kani)]
impl kani::Arbitrary for SecretResultPolicy {
    fn any() -> Self {
        if kani::any() { Self::Allow } else { Self::Deny }
    }
}

impl ResourceContract {
    pub const DEFAULT: Self = Self {
        max_steps: 10_000,
        max_slots: 1_024,
        max_constants: u16::MAX,
        max_accessors: 8_192,
        max_expressions: 4_096,
        max_expr_stack: 64,
        max_step_budget_per_tick: 10_000,
        max_transitions_per_tick: 10_000,
        max_input_bytes: 1_048_576,
        max_output_bytes: 262_144,
        max_blob_bytes: 16_777_216,
        max_ipc_payload_bytes: 1_048_576,
        max_retry_attempts: 3,
        max_fanout: 64,
        max_collect_items: 1_024,
        max_queue_depth: 1_024,
        max_journal_batch_bytes: 1_048_576,
        allows_secret_results: SecretResultPolicy::Deny,
    };
}
