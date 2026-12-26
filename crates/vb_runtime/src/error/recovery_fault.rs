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
        E::ShardAllocationFailed { .. }
        | E::TraceCapacityOverflow { .. }
        | E::ShutdownInProgress
        | E::JournalPoisoned
        | E::JournalFull { .. }
        | E::RollbackFailed { .. }
        | E::UnsupportedAsyncStrictAck
        | E::CommandQueueCapacityExceeded { .. }
        | E::ActiveRunCapacityZero
        | E::OpenGateCapacityZero
        | E::ShardNotFound { .. }
        | E::UnsupportedDurabilityProfile { .. }
        | E::IntrospectionEpochExhausted
        | E::RecoveryNotAvailable => RecoveryFault::Engine,
        E::SecretUnavailable
        | E::PerRunQueueDepthExceeded { .. }
        | E::RunNotFound
        | E::NotResumable { .. }
        | E::RunAlreadyExists
        | E::UnsupportedOperation { .. }
        | E::Core { .. }
        | E::InvalidActionCompletion
        | E::InvalidGateDecisionRecord
        | E::InvalidGateOpenedRecord
        | E::GateAlreadyOpen { .. }
        | E::GateNotOpen { .. }
        | E::GateEvaluationFailed { .. }
        | E::GateRunNotSuspendable { .. }
        | E::GateJournalBudgetExceeded { .. }
        | E::GateWrongDelegate { .. }
        | E::GateRunMismatch { .. }
        | E::GateOpenBlocksResume { .. }
        | E::StaleAttempt { .. }
        | E::StaleFencingToken { .. }
        | E::AttemptBeyondMax { .. }
        | E::RetryBlockedOnUndrainedJournal { .. }
        | E::InvalidTimerFire
        | E::UnsupportedFullRecoveryHydration
        | E::InvalidRecoveryHydration
        | E::AdmissionArtifactNotFound { .. }
        | E::AdmissionArtifactInvalid { .. }
        | E::ResourceAccountingUnderflow { .. }
        | E::AdmissionArtifactDigestMismatch { .. }
        | E::AdmissionCapabilityDenied { .. }
        | E::AdmissionCapabilityCountMismatch { .. }
        | E::AdmissionActionRegistryMismatch { .. }
        | E::AdmissionActionAbiDigestMismatch { .. }
        | E::AdmissionArtifactStale { .. }
        | E::CompatGateBlocked { .. }
        | E::AdmissionDigestMismatch { .. }
        | E::EncodeFailed
        | E::UnsupportedRuntimeJournalEventMapping { .. }
        | E::RuntimeJournalTimestampOutOfRange { .. }
        | E::ActionOutputLengthMismatch { .. }
        | E::ActionOutputTooLarge { .. }
        | E::ActionOutputBlobTooLarge { .. }
        | E::ActionTaintDowngrade { .. }
        | E::SecretResultNotAllowed
        | E::IpcPayloadSizeExceeded { .. }
        | E::EngineDriveFailed { .. }
        | E::MigrateSelf
        | E::RecoveryCannotResume { .. }
        | E::Recovery { .. }
        | E::RuntimeInputSlotKindMismatch { .. }
        | E::ContractValidationError { .. } => RecoveryFault::Run,
    }
}

#[cfg(test)]
#[path = "recovery_fault_tests.rs"]
mod tests;
