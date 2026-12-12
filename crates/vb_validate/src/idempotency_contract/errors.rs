#![forbid(unsafe_code)]

use thiserror::Error;
use vb_core::action::{Idempotency, RetrySafety, SideEffect};
use vb_core::ids::ActionId;

pub type IdempotencyContractResult<T> = Result<T, IdempotencyContractError>;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("IDEMPOTENCY_CONTRACT_VIOLATIONS")]
pub struct IdempotencyContractErrors(pub Box<[IdempotencyContractViolation]>);

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum IdempotencyContractError {
    #[error("ACTION_CONTRACT_MISSING")]
    ActionContractMissing {
        action_id: ActionId,
        node_index: usize,
    },
    #[error("ACTION_CONTRACT_ORPHAN")]
    ActionContractOrphan { action_id: ActionId },
    #[error(transparent)]
    IdempotencyViolations(IdempotencyContractErrors),
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum IdempotencyContractViolation {
    #[error("IDEMPOTENCY_RETRY_UNSAFE")]
    SideEffectingRetryUnsafe {
        action: ActionId,
        side_effect: SideEffect,
        idempotency: Idempotency,
        retry_safety: RetrySafety,
    },
    #[error("IDEMPOTENCY_AT_LEAST_ONCE_EXTERNAL")]
    SideEffectingAtLeastOnceExternal {
        action: ActionId,
        side_effect: SideEffect,
        idempotency: Idempotency,
        retry_safety: RetrySafety,
    },
    #[error("IDEMPOTENCY_SIDE_EFFECTING_DETERMINISTIC_PURE")]
    SideEffectingDeterministicPure {
        action: ActionId,
        side_effect: SideEffect,
        idempotency: Idempotency,
        retry_safety: RetrySafety,
    },
    #[error("IDEMPOTENCY_INVALID_CONTRACT")]
    InvalidContract {
        action: ActionId,
        side_effect: SideEffect,
        idempotency: Idempotency,
        retry_safety: RetrySafety,
    },
}

impl IdempotencyContractViolation {
    #[must_use]
    pub const fn reason_category(&self) -> &'static str {
        match self {
            Self::SideEffectingRetryUnsafe { .. } => "IDEMPOTENCY_RETRY_UNSAFE",
            Self::SideEffectingAtLeastOnceExternal { .. } => "IDEMPOTENCY_AT_LEAST_ONCE_EXTERNAL",
            Self::SideEffectingDeterministicPure { .. } => {
                "IDEMPOTENCY_SIDE_EFFECTING_DETERMINISTIC_PURE"
            }
            Self::InvalidContract { .. } => "IDEMPOTENCY_INVALID_CONTRACT",
        }
    }
}
