#![forbid(unsafe_code)]
//! Public error and violation types for verifier idempotency contract checks.

use thiserror::Error;
use vb_core::action::{Idempotency, RetrySafety, SideEffect};
use vb_core::ids::ActionId;

/// Result type for verifier idempotency contract checks.
pub type IdempotencyContractResult<T> = Result<T, IdempotencyContractError>;

/// Accumulated idempotency contract violations in deterministic traversal order.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("IDEMPOTENCY_CONTRACT_VIOLATIONS")]
pub struct IdempotencyContractErrors(pub Box<[IdempotencyContractViolation]>);

/// Workflow-level idempotency contract failure.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum IdempotencyContractError {
    /// A Do node references an action absent from the workflow registry.
    #[error("ACTION_CONTRACT_MISSING")]
    ActionContractMissing {
        /// Missing action identifier.
        action_id: ActionId,
        /// Referencing node index.
        node_index: usize,
    },
    /// A workflow-specific registry entry is unused by the workflow.
    #[error("ACTION_CONTRACT_ORPHAN")]
    ActionContractOrphan {
        /// Orphan action identifier.
        action_id: ActionId,
    },
    /// One or more side-effecting idempotency declarations are invalid.
    #[error(transparent)]
    IdempotencyViolations(IdempotencyContractErrors),
}

/// Single statically detectable idempotency contract violation.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum IdempotencyContractViolation {
    /// Side-effecting actions may not declare retry-unsafe behavior.
    #[error("IDEMPOTENCY_RETRY_UNSAFE")]
    SideEffectingRetryUnsafe {
        /// Violating action identifier.
        action: ActionId,
        /// Declared side-effect class.
        side_effect: SideEffect,
        /// Declared idempotency class.
        idempotency: Idempotency,
        /// Declared retry-safety class.
        retry_safety: RetrySafety,
    },
    /// Side-effecting actions may not declare at-least-once external behavior.
    #[error("IDEMPOTENCY_AT_LEAST_ONCE_EXTERNAL")]
    SideEffectingAtLeastOnceExternal {
        /// Violating action identifier.
        action: ActionId,
        /// Declared side-effect class.
        side_effect: SideEffect,
        /// Declared idempotency class.
        idempotency: Idempotency,
        /// Declared retry-safety class.
        retry_safety: RetrySafety,
    },
    /// Side-effecting actions may not declare deterministic-pure semantics.
    #[error("IDEMPOTENCY_SIDE_EFFECTING_DETERMINISTIC_PURE")]
    SideEffectingDeterministicPure {
        /// Violating action identifier.
        action: ActionId,
        /// Declared side-effect class.
        side_effect: SideEffect,
        /// Declared idempotency class.
        idempotency: Idempotency,
        /// Declared retry-safety class.
        retry_safety: RetrySafety,
    },
    /// Contract has an unrecognized or future-side-effect/retry-safety/idempotency
    /// combination that cannot be statically analysed.
    #[error("IDEMPOTENCY_INVALID_CONTRACT")]
    InvalidContract {
        /// Violating action identifier.
        action: ActionId,
        /// Declared side-effect class.
        side_effect: SideEffect,
        /// Declared idempotency class.
        idempotency: Idempotency,
        /// Declared retry-safety class.
        retry_safety: RetrySafety,
    },
}

impl IdempotencyContractViolation {
    /// Stable machine-readable diagnostic category.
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
