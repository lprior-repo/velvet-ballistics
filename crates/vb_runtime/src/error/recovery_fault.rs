use super::RuntimeError;
use vb_storage::{JournalError, JournalFault};

/// What an error while recovering one stored run says about the other runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryFault {
    /// Only this run cannot be resumed.
    Run,
    /// The run is sound, but the engine has no place for it now.
    Capacity,
    /// The store or the engine is unusable for every run.
    Engine,
}

impl RuntimeError {
    #[must_use]
    pub fn recovery_fault(&self) -> RecoveryFault {
        match self {
            Self::RollbackFailed {
                primary, rollback, ..
            } => worse(leaf_fault(primary), leaf_fault(rollback)),
            other => leaf_fault(other),
        }
    }

    /// Keeps a failing store apart from a record that does not decode.
    pub(crate) fn from_recovery_read(error: JournalError) -> Self {
        match error.fault() {
            JournalFault::Store => Self::from(error),
            JournalFault::Record => Self::Recovery {
                error: error.to_string(),
            },
        }
    }
}

/// A refusal that was rolled back badly is a refusal, never a wait for a place.
fn worse(primary: RecoveryFault, rollback: RecoveryFault) -> RecoveryFault {
    if primary == RecoveryFault::Engine || rollback == RecoveryFault::Engine {
        RecoveryFault::Engine
    } else {
        RecoveryFault::Run
    }
}

fn stored(error: &JournalError) -> RecoveryFault {
    match error.fault() {
        JournalFault::Record => RecoveryFault::Run,
        JournalFault::Store => RecoveryFault::Engine,
    }
}

// Pattern helpers keep the match exhaustive while grouping related errors.
// Only leaf_fault decides how a family affects recovery.
macro_rules! engine_failures {
    () => {
        RuntimeError::ShardAllocationFailed { .. }
            | RuntimeError::TraceCapacityOverflow { .. }
            | RuntimeError::ShutdownInProgress
            | RuntimeError::JournalPoisoned
            | RuntimeError::JournalFull { .. }
            | RuntimeError::RollbackFailed { .. }
            | RuntimeError::UnsupportedAsyncStrictAck
            | RuntimeError::CommandQueueCapacityExceeded { .. }
            | RuntimeError::ActiveRunCapacityZero
            | RuntimeError::OpenGateCapacityZero
            | RuntimeError::ShardNotFound { .. }
            | RuntimeError::UnsupportedDurabilityProfile { .. }
            | RuntimeError::IntrospectionEpochExhausted
            | RuntimeError::RecoveryNotAvailable
    };
}

macro_rules! run_state_failures {
    () => {
        RuntimeError::SecretUnavailable
            | RuntimeError::PerRunQueueDepthExceeded { .. }
            | RuntimeError::RunNotFound
            | RuntimeError::NotResumable { .. }
            | RuntimeError::RunAlreadyExists
            | RuntimeError::UnsupportedOperation { .. }
            | RuntimeError::Core { .. }
            | RuntimeError::InvalidActionCompletion
    };
}

macro_rules! gate_failures {
    () => {
        RuntimeError::InvalidGateDecisionRecord
            | RuntimeError::InvalidGateOpenedRecord
            | RuntimeError::GateAlreadyOpen { .. }
            | RuntimeError::GateNotOpen { .. }
            | RuntimeError::GateEvaluationFailed { .. }
            | RuntimeError::GateRunNotSuspendable { .. }
            | RuntimeError::GateJournalBudgetExceeded { .. }
            | RuntimeError::GateWrongDelegate { .. }
            | RuntimeError::GateRunMismatch { .. }
            | RuntimeError::GateOpenBlocksResume { .. }
    };
}

macro_rules! attempt_failures {
    () => {
        RuntimeError::StaleAttempt { .. }
            | RuntimeError::StaleFencingToken { .. }
            | RuntimeError::AttemptBeyondMax { .. }
            | RuntimeError::RetryBlockedOnUndrainedJournal { .. }
            | RuntimeError::InvalidTimerFire
            | RuntimeError::UnsupportedFullRecoveryHydration
            | RuntimeError::InvalidRecoveryHydration
    };
}

macro_rules! admission_failures {
    () => {
        RuntimeError::AdmissionArtifactNotFound { .. }
            | RuntimeError::AdmissionArtifactInvalid { .. }
            | RuntimeError::ResourceAccountingUnderflow { .. }
            | RuntimeError::AdmissionArtifactDigestMismatch { .. }
            | RuntimeError::AdmissionCapabilityDenied { .. }
            | RuntimeError::AdmissionCapabilityCountMismatch { .. }
            | RuntimeError::AdmissionActionRegistryMismatch { .. }
            | RuntimeError::AdmissionActionAbiDigestMismatch { .. }
            | RuntimeError::AdmissionArtifactStale { .. }
            | RuntimeError::CompatGateBlocked { .. }
            | RuntimeError::AdmissionDigestMismatch { .. }
    };
}

macro_rules! journal_failures {
    () => {
        RuntimeError::EncodeFailed
            | RuntimeError::UnsupportedRuntimeJournalEventMapping { .. }
            | RuntimeError::RuntimeJournalTimestampOutOfRange { .. }
    };
}

macro_rules! output_failures {
    () => {
        RuntimeError::ActionOutputLengthMismatch { .. }
            | RuntimeError::ActionOutputTooLarge { .. }
            | RuntimeError::ActionOutputBlobTooLarge { .. }
            | RuntimeError::ActionTaintDowngrade { .. }
            | RuntimeError::SecretResultNotAllowed
            | RuntimeError::IpcPayloadSizeExceeded { .. }
    };
}

macro_rules! execution_failures {
    () => {
        RuntimeError::EngineDriveFailed { .. }
            | RuntimeError::MigrateSelf
            | RuntimeError::RecoveryCannotResume { .. }
            | RuntimeError::Recovery { .. }
            | RuntimeError::RuntimeInputSlotKindMismatch { .. }
            | RuntimeError::ContractValidationError { .. }
    };
}

/// Every variant is named, so a new one has to be placed. A rollback failure
/// inside another one is taken as a fault of the engine.
fn leaf_fault(error: &RuntimeError) -> RecoveryFault {
    use RuntimeError as E;
    match error {
        E::StorageJournalAppend { source } | E::AdmissionHeaderPersistenceFailed { source } => {
            stored(source)
        }
        E::QueueFull
        | E::ActiveRunCapacityExceeded { .. }
        | E::FramePoolUnavailable
        | E::ResourceQuotaExceeded { .. }
        | E::OpenGateCapacityExceeded { .. } => RecoveryFault::Capacity,
        engine_failures!() => RecoveryFault::Engine,
        run_state_failures!()
        | gate_failures!()
        | attempt_failures!()
        | admission_failures!()
        | journal_failures!()
        | output_failures!()
        | execution_failures!() => RecoveryFault::Run,
    }
}

#[cfg(test)]
#[path = "recovery_fault_tests.rs"]
mod tests;
