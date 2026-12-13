use super::name::ActionName;
use crate::capability::Capability;
use crate::ids::ActionId;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
#[non_exhaustive]
pub enum Idempotency {
    DeterministicPure = 0,
    IdempotentExternal = 1,
    AtLeastOnceExternal = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
#[non_exhaustive]
pub enum SideEffect {
    None = 0,
    Writes = 1,
    Sends = 2,
    Creates = 3,
    Destroys = 4,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
#[non_exhaustive]
pub enum RetrySafety {
    Safe = 0,
    KeyRequired = 1,
    Unsafe = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
#[non_exhaustive]
pub enum RetryPolicy {
    Retryable = 0,
    NonRetryable = 1,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[non_exhaustive]
pub enum IdempotencyViolation {
    #[error("action has side-effect {0:?} but no idempotency key")]
    MissingKey(SideEffect),
    #[error("idempotency key ingredient contains secret-tainted value at slot {0}")]
    SecretInKey(u32),
    #[error("idempotency key ingredient contains random value at slot {0}")]
    RandomInKey(u32),
    #[error("idempotency key ingredient contains time-dependent value at slot {0}")]
    TimeInKey(u32),
    #[error("idempotency key ingredient slot is unavailable at slot {0}")]
    UnavailableKeySlot(u32),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ActionContract {
    pub id: ActionId,
    pub name: ActionName,
    pub input_slot_count: u16,
    pub output_slot_count: u16,
    pub max_input_bytes: u32,
    pub max_output_bytes: u32,
    pub timeout_ms: u64,
    pub idempotency: Idempotency,
    pub side_effect: SideEffect,
    pub retry_safety: RetrySafety,
    pub required_capabilities: Box<[Capability]>,
}
