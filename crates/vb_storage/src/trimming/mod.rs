#![forbid(unsafe_code)]

use crate::{EventSeq, JournalError};
use vb_core::RunId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrimPolicy {
    pub skip_noop_runs: bool,
    pub retain_last_n_terminal: u32,
}

impl Default for TrimPolicy {
    fn default() -> Self {
        Self {
            skip_noop_runs: true,
            retain_last_n_terminal: 10,
        }
    }
}

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum TrimError {
    #[error("fjall operation failed: {0}")]
    Fjall(#[from] fjall::Error),
    #[error("journal error: {0}")]
    Journal(#[from] JournalError),
    #[error("no durable snapshot for run {run:?}")]
    NoDurableSnapshot { run: RunId },
    #[error("retention policy blocks trim for run {run:?}")]
    RetentionPolicyBlocks { run: RunId },
    #[error(
        "cannot trim run {run:?} below {cutoff_seq:?}: cold recovery requires the full journal"
    )]
    DestructiveTrimDisabled { run: RunId, cutoff_seq: EventSeq },
    #[error("trim operation incomplete")]
    IncompleteTrim { deleted_count: u64 },
}

impl TrimError {
    pub const NO_DURABLE_SNAPSHOT_CODE: vb_core::DiagnosticCode =
        vb_core::DiagnosticCode::new(0x4101);
    pub const RETENTION_POLICY_BLOCKS_CODE: vb_core::DiagnosticCode =
        vb_core::DiagnosticCode::new(0x4103);
    pub const INCOMPLETE_TRIM_CODE: vb_core::DiagnosticCode = vb_core::DiagnosticCode::new(0x4102);
    pub const DESTRUCTIVE_TRIM_DISABLED_CODE: vb_core::DiagnosticCode =
        vb_core::DiagnosticCode::new(0x4104);

    #[must_use]
    pub const fn diagnostic_code(&self) -> vb_core::DiagnosticCode {
        match self {
            Self::Fjall(_) => JournalError::FJALL_CODE,
            Self::Journal(inner) => inner.diagnostic_code(),
            Self::NoDurableSnapshot { .. } => Self::NO_DURABLE_SNAPSHOT_CODE,
            Self::RetentionPolicyBlocks { .. } => Self::RETENTION_POLICY_BLOCKS_CODE,
            Self::IncompleteTrim { .. } => Self::INCOMPLETE_TRIM_CODE,
            Self::DestructiveTrimDisabled { .. } => Self::DESTRUCTIVE_TRIM_DISABLED_CODE,
        }
    }
}

pub type TrimResult<T> = Result<T, TrimError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrimmedRunResult {
    pub run: RunId,
    pub deleted_count: u64,
    pub cutoff_seq: EventSeq,
    pub status: TrimStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum TrimStatus {
    Trimmed,
    NoOp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum TrimEligibility {
    Eligible {
        run: RunId,
        safe_point: EventSeq,
        events_trimmable: u64,
    },
    Blocked {
        run: RunId,
        blocker: TrimBlocker,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum TrimBlocker {
    NoDurableSnapshot,
    RetentionPolicy { retain_last_n_terminal: u32 },
    DestructiveTrimDisabled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrimDiagnostic {
    pub runs: Vec<TrimEligibility>,
    pub total_runs: u64,
    pub eligible_runs: u64,
    pub blocked_runs: u64,
    pub total_events_trimmable: u64,
}

pub(crate) mod helpers;
pub(crate) mod logic;
pub(crate) mod retention;

#[cfg(test)]
mod tests;
