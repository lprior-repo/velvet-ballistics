#![forbid(unsafe_code)]

use super::RecoveryError;

impl core::fmt::Display for RecoveryError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Journal(inner) => {
                write!(f, "journal error during recovery: {inner}")
            }
            Self::WorkflowSourceDigestMismatch { expected, found } => {
                write!(
                    f,
                    "workflow source digest mismatch: expected {expected:?}, found {found:?}"
                )
            }
            Self::CompiledIrDigestMismatch { expected, found } => {
                write!(
                    f,
                    "compiled IR digest mismatch: expected {expected:?}, found {found:?}"
                )
            }
            Self::ActionAbiMismatch { action_id } => {
                write!(f, "action ABI digest mismatch for action {action_id:?}")
            }
            Self::PolicyDigestMismatch { step } => {
                write!(f, "policy digest mismatch for step {step:?}")
            }
            Self::NonIdempotentActionBlocked { action, step } => {
                write!(
                    f,
                    "non-idempotent action {action:?} at step {step:?} cannot be re-executed during recovery"
                )
            }
            Self::ReplayDivergence { step, detail } => {
                write!(f, "replay divergence at step {step:?}: {detail}")
            }
            Self::SlotTaintReadFailed { slot } => {
                write!(f, "slot taint read_taint failed for slot {slot:?}")
            }
            Self::CorruptSlotTaint { slot } => {
                write!(f, "slot taint metadata corrupt for slot {slot:?}")
            }
            Self::NoRecoveryData { run } => {
                write!(f, "no recovery data found for run {run:?}")
            }
            Self::CorruptSnapshot { run, seq } => {
                write!(f, "snapshot corrupt for run {run:?} at seq {seq:?}")
            }
            Self::MissingSnapshot { run, seq } => {
                write!(f, "no snapshot found for run {run:?} at seq {seq:?}")
            }
            Self::TerminalStateMismatch { expected, found } => {
                write!(
                    f,
                    "recovery terminal state mismatch: expected {expected:?}, found {found:?}"
                )
            }
            Self::FrameDimensionOverflow { run } => {
                write!(f, "recovery frame dimension overflow for run {run:?}")
            }
            Self::UnsupportedFrameSeed { run, reason } => {
                write!(
                    f,
                    "recovery frame seed is not resumable for run {run:?}: {reason}"
                )
            }
            Self::ArtifactNotFound { digest } => {
                write!(f, "artifact not found for recovery: {digest:?}")
            }
            Self::ArtifactDecodeFailed => {
                write!(f, "artifact decode failed during recovery")
            }
        }
    }
}

impl std::error::Error for RecoveryError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Journal(inner) => Some(inner),
            Self::WorkflowSourceDigestMismatch { .. }
            | Self::CompiledIrDigestMismatch { .. }
            | Self::ActionAbiMismatch { .. }
            | Self::PolicyDigestMismatch { .. }
            | Self::NonIdempotentActionBlocked { .. }
            | Self::ReplayDivergence { .. }
            | Self::SlotTaintReadFailed { .. }
            | Self::CorruptSlotTaint { .. }
            | Self::NoRecoveryData { .. }
            | Self::CorruptSnapshot { .. }
            | Self::MissingSnapshot { .. }
            | Self::TerminalStateMismatch { .. }
            | Self::FrameDimensionOverflow { .. }
            | Self::UnsupportedFrameSeed { .. }
            | Self::ArtifactNotFound { .. }
            | Self::ArtifactDecodeFailed => None,
        }
    }
}
