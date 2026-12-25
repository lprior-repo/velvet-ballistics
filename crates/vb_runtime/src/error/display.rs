use super::RuntimeError;

impl std::fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some(message) = runtime_error_static_message(self) {
            f.write_str(message)
        } else {
            write_runtime_error_dynamic(self, f)
        }
    }
}

fn runtime_error_static_message(error: &RuntimeError) -> Option<&'static str> {
    static_runtime_message_primary(error)
        .or_else(|| static_runtime_message_admission(error))
        .or_else(|| static_runtime_message_recovery(error))
}

fn static_runtime_message_primary(error: &RuntimeError) -> Option<&'static str> {
    match error {
        RuntimeError::SecretUnavailable => {
            Some("SECRET_UNAVAILABLE: secret requirement unavailable")
        }
        RuntimeError::QueueFull => Some("queue full"),
        RuntimeError::RuntimeInputSlotKindMismatch { .. } => {
            Some("runtime input slot kind mismatch")
        }
        RuntimeError::RunNotFound => Some("run not found"),
        RuntimeError::RunAlreadyExists => Some("run already exists"),
        RuntimeError::ShutdownInProgress => Some("shutdown in progress"),
        RuntimeError::JournalPoisoned => Some("runtime journal lock poisoned"),
        RuntimeError::UnsupportedAsyncStrictAck => {
            Some("queued strict journal ack is unsupported without persisted-before-ack proof")
        }
        RuntimeError::FramePoolUnavailable => Some("frame pool unavailable"),
        RuntimeError::InvalidActionCompletion => Some("invalid action completion"),
        RuntimeError::InvalidGateDecisionRecord => {
            Some("gate outcome record is structurally invalid")
        }
        RuntimeError::InvalidGateOpenedRecord => Some("gate opened record is structurally invalid"),
        RuntimeError::InvalidTimerFire => Some("invalid timer fire"),
        _ => None,
    }
}

fn static_runtime_message_admission(error: &RuntimeError) -> Option<&'static str> {
    match error {
        RuntimeError::AdmissionArtifactNotFound { .. } => {
            Some("admission rejected: artifact not found")
        }
        RuntimeError::AdmissionArtifactInvalid { .. } => {
            Some("admission rejected: artifact invalid")
        }
        RuntimeError::ResourceQuotaExceeded { .. } => Some("resource quota exceeded at admission"),
        RuntimeError::ResourceAccountingUnderflow { .. } => Some("resource quota ledger underflow"),
        RuntimeError::AdmissionArtifactDigestMismatch { .. } => {
            Some("admission rejected: artifact digest mismatch")
        }
        RuntimeError::AdmissionArtifactStale { .. } => {
            Some("admission rejected: artifact certificate is stale")
        }
        RuntimeError::AdmissionDigestMismatch { .. } => {
            Some("admission rejected: artifact digest mismatch")
        }
        RuntimeError::AdmissionCapabilityDenied { .. } => {
            Some("admission rejected: capability denied")
        }
        RuntimeError::AdmissionCapabilityCountMismatch { .. } => {
            Some("admission rejected: capability count mismatch")
        }
        RuntimeError::AdmissionActionRegistryMismatch { .. } => {
            Some("admission rejected: action registry mismatch")
        }
        RuntimeError::AdmissionActionAbiDigestMismatch { .. } => {
            Some("admission rejected: action ABI digest mismatch")
        }
        RuntimeError::AdmissionHeaderPersistenceFailed { .. } => {
            Some("admission durability failed: header persistence failed")
        }
        _ => None,
    }
}

fn static_runtime_message_recovery(error: &RuntimeError) -> Option<&'static str> {
    match error {
        RuntimeError::OpenGateCapacityZero => Some("open gate capacity cannot be zero"),
        RuntimeError::RecoveryNotAvailable => {
            Some("durable recovery is not available for this journal profile")
        }
        RuntimeError::UnsupportedFullRecoveryHydration => {
            Some("full run frame recovery hydration is unsupported")
        }
        RuntimeError::InvalidRecoveryHydration => Some("invalid recovery frame hydration"),
        RuntimeError::ActiveRunCapacityZero => Some("active run capacity cannot be zero"),
        RuntimeError::EncodeFailed => Some("slot value encoding failed"),
        RuntimeError::RetryCheckpointUnencodable { .. } => {
            Some("retry checkpoint could not be encoded; the run failure was refused")
        }
        RuntimeError::SecretResultNotAllowed => {
            Some("secret-tainted answer payload is not allowed by resource contract")
        }
        RuntimeError::EngineDriveFailed { .. } => Some("deterministic engine drive failed"),
        RuntimeError::RetryBlockedOnUndrainedJournal { .. } => {
            Some("retry blocked on undrained journal events")
        }
        RuntimeError::MigrateSelf => Some("migration target is the source shard"),
        RuntimeError::IntrospectionEpochExhausted => {
            Some("introspection registry epoch space exhausted (u64::MAX)")
        }
        _ => None,
    }
}

mod dynamic;
use self::dynamic::write_runtime_error_dynamic;

impl std::error::Error for RuntimeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Core { source } => Some(source.as_ref()),
            Self::GateEvaluationFailed { source } => Some(source),
            Self::StorageJournalAppend { source } => Some(source.as_ref()),
            Self::RollbackFailed { primary, .. } => Some(primary.as_ref()),
            Self::AdmissionHeaderPersistenceFailed { source } => Some(source.as_ref()),
            Self::EngineDriveFailed { source, .. } => Some(source.as_ref()),
            Self::CompatGateBlocked { source, .. } => Some(source),
            _ => None,
        }
    }
}
