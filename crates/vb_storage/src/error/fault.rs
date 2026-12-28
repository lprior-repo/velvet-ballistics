#![forbid(unsafe_code)]

use super::JournalError;
use crate::TrimError;

/// What a storage error says about everything else in the store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JournalFault {
    /// Something stored, or asked to be stored, is wrong. Other records are unaffected.
    Record,
    /// The store itself cannot be read or written, so no record can be trusted to be served.
    Store,
}

impl JournalError {
    #[must_use]
    pub fn fault(&self) -> JournalFault {
        match self {
            Self::CompiledIrReadback(source) => leaf_fault(source),
            Self::Trim(source) => trim_fault(source),
            other => leaf_fault(other),
        }
    }
}

fn trim_fault(error: &TrimError) -> JournalFault {
    match error {
        TrimError::Fjall(_) => JournalFault::Store,
        TrimError::Journal(source) => leaf_fault(source),
        TrimError::NoDurableSnapshot { .. }
        | TrimError::RetentionPolicyBlocks { .. }
        | TrimError::DestructiveTrimDisabled { .. }
        | TrimError::IncompleteTrim { .. } => JournalFault::Record,
    }
}

/// Every variant is named, so a new one has to be placed. An error that wraps
/// another one twice is taken as a fault of the store.
fn leaf_fault(error: &JournalError) -> JournalFault {
    use JournalError as E;
    match error {
        E::Fjall(_)
        | E::CompiledIrReadback(_)
        | E::Trim(_)
        | E::WriteLockPoisoned
        | E::QueueCapacity
        | E::QueueShutdown
        | E::BatchAborted
        | E::AdmissionJournalFailed
        | E::StrictDurabilityFailed
        | E::ClockUnavailable
        | E::InvalidConfig { .. }
        | E::UnsupportedReadOnly
        | E::ProcessLockHeld { .. }
        | E::ProcessLockIo { .. }
        | E::EmergencyDenyMarkerUnsupportedVersion { .. }
        | E::EmergencyDenyMarkerMalformed => JournalFault::Store,
        E::Encode(_)
        | E::PostcardEncodeFailed(_)
        | E::KeyCapacity
        | E::DuplicateEvent { .. }
        | E::DuplicateStagedKey { .. }
        | E::AppendBeforeRetainedBaseline { .. }
        | E::QueueFull
        | E::JournalBatchBytesExceeded { .. }
        | E::WrongRun { .. }
        | E::SequenceGap { .. }
        | E::ReplayKeyMismatch { .. }
        | E::ReplayEnvelopeSequenceMismatch { .. }
        | E::SequenceOverflow
        | E::BadMagic { .. }
        | E::UnsupportedSchemaVersion { .. }
        | E::MigrationRequired { .. }
        | E::UnknownRecordKind { .. }
        | E::RecordKindFamilyMismatch { .. }
        | E::RecordKindPayloadMismatch { .. }
        | E::HeaderLengthMismatch { .. }
        | E::PayloadTooLarge { .. }
        | E::HeaderChecksumMismatch
        | E::PayloadDigestMismatch
        | E::UnexpectedEof
        | E::MalformedKeyspaceRow { .. }
        | E::PostcardDecodeFailed(_)
        | E::InvalidEvent
        | E::ArtifactMalformed
        | E::ArtifactValidation(_)
        | E::ArtifactActionRegistry(_)
        | E::WorkflowReconstruction(_)
        | E::AdmissionAllocationFailed(_)
        | E::ArtifactChecksumMismatch
        | E::InvalidGateCount { .. }
        | E::MissingRequiredProofFlag { .. }
        | E::ArtifactNotFound { .. }
        | E::AdmissionRequired
        | E::ArtifactInvalid { .. }
        | E::InputTooLarge { .. }
        | E::InputSchemaMismatch
        | E::OwnedInputs(_)
        | E::CapabilityDenied
        | E::SecretUnavailable
        | E::RunAlreadyExists
        | E::InvalidRunId { .. }
        | E::ActiveRunCapacityExceeded
        | E::FrameAllocationFailed
        | E::IndexStatusStateCollision { .. }
        | E::IndexRecordKeyMismatch { .. }
        | E::TooManyEvents { .. }
        | E::ReplayAllocationFailed { .. }
        | E::ArtifactVersionIncompatible { .. } => JournalFault::Record,
    }
}

#[cfg(test)]
#[path = "fault_tests.rs"]
mod tests;
