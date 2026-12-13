use super::contract::RetryPolicy;
use crate::ids::{ActionId, BlobId};
use crate::value::Taint;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub type ActionResult<T> = Result<T, ActionError>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionFailure {
    pub code: ActionFailureCode,
    pub retry_policy: RetryPolicy,
    pub taint: Taint,
    pub detail: Option<BlobId>,
    pub encoded_len: u32,
}

impl ActionFailureCode {
    #[must_use]
    pub const fn is_transient(self) -> bool {
        match self {
            Self::Rejected | Self::InvalidInput | Self::PermissionDenied => false,
            Self::Timeout
            | Self::RateLimited
            | Self::ResourceExhausted
            | Self::ExternalUnavailable
            | Self::Conflict
            | Self::Unknown => true,
        }
    }
}

impl From<ActionFailureCode> for ActionFailure {
    fn from(code: ActionFailureCode) -> Self {
        let retry_policy = match code {
            ActionFailureCode::Rejected => RetryPolicy::NonRetryable,
            ActionFailureCode::Timeout => RetryPolicy::Retryable,
            ActionFailureCode::RateLimited => RetryPolicy::Retryable,
            ActionFailureCode::ResourceExhausted => RetryPolicy::Retryable,
            ActionFailureCode::ExternalUnavailable => RetryPolicy::Retryable,
            ActionFailureCode::InvalidInput => RetryPolicy::NonRetryable,
            ActionFailureCode::PermissionDenied => RetryPolicy::NonRetryable,
            ActionFailureCode::Conflict => RetryPolicy::Retryable,
            ActionFailureCode::Unknown => RetryPolicy::NonRetryable,
        };
        Self {
            code,
            retry_policy,
            taint: Taint::Clean,
            detail: None,
            encoded_len: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
#[non_exhaustive]
pub enum ActionFailureCode {
    Rejected = 0,
    Timeout = 1,
    RateLimited = 2,
    ResourceExhausted = 3,
    ExternalUnavailable = 4,
    InvalidInput = 5,
    PermissionDenied = 6,
    Conflict = 7,
    Unknown = 255,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Error)]
#[non_exhaustive]
pub enum ActionError {
    #[error("unknown action: {action:?}")]
    UnknownAction { action: ActionId },
    #[error("invalid action ticket")]
    InvalidTicket,
    #[error("action payload too large: {actual_bytes} bytes, max {max_bytes}")]
    PayloadTooLarge { max_bytes: u32, actual_bytes: u32 },
    #[error("action output slot out of bounds: {slot}, max {max_slots}")]
    OutputSlotOutOfBounds { slot: u16, max_slots: u16 },
    #[error("non-idempotent action replay blocked")]
    NonIdempotentReplayBlocked,
    #[error("action completion already recorded")]
    CompletionAlreadyRecorded,
    #[error("action dispatch queue full")]
    QueueFull,
    #[error("action output encoding failed")]
    EncodingFailed,
    #[error("action dispatch failed")]
    DispatchFailed,
}

impl ActionError {
    pub const REFERENCE_MISSING_RUNTIME_CODE: &str = "REFERENCE_MISSING";
    pub const ACTION_FAILED_RUNTIME_CODE: &str = "ACTION_FAILED";
    pub const PAYLOAD_TOO_LARGE_RUNTIME_CODE: &str = "PAYLOAD_TOO_LARGE";
    pub const QUEUE_FULL_RUNTIME_CODE: &str = "QUEUE_FULL";

    #[must_use]
    pub const fn runtime_code(&self) -> Option<&'static str> {
        match self {
            Self::UnknownAction { .. } => Some(Self::REFERENCE_MISSING_RUNTIME_CODE),
            Self::PayloadTooLarge { .. } => Some(Self::PAYLOAD_TOO_LARGE_RUNTIME_CODE),
            Self::QueueFull => Some(Self::QUEUE_FULL_RUNTIME_CODE),
            Self::EncodingFailed | Self::DispatchFailed => Some(Self::ACTION_FAILED_RUNTIME_CODE),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ActionFailureCode;

    #[test]
    fn transient_classification_is_explicit_per_code() {
        let expected = [
            (ActionFailureCode::Rejected, false),
            (ActionFailureCode::Timeout, true),
            (ActionFailureCode::RateLimited, true),
            (ActionFailureCode::ResourceExhausted, true),
            (ActionFailureCode::ExternalUnavailable, true),
            (ActionFailureCode::InvalidInput, false),
            (ActionFailureCode::PermissionDenied, false),
            (ActionFailureCode::Conflict, true),
            (ActionFailureCode::Unknown, true),
        ];
        for (code, transient) in expected {
            assert_eq!(code.is_transient(), transient, "code {code:?}");
        }
    }
}
