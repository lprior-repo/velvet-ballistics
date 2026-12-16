use proptest::prelude::*;
use vb_storage::JournalError;

proptest! {
    #[test]
    fn proptest_decode_record_errors_are_typed(data in prop::collection::vec(any::<u8>(), 0..2048)) {
        let result = vb_storage::decode_record::<vb_storage::JournalEvent>(
            &data,
            vb_storage::MAGIC_JOURNAL_EVENT,
            1024,
        );
        if let Err(error) = result {
            assert_known_journal_error(error)?;
        }

        let result = vb_storage::decode_record::<vb_storage::JournalEvent>(
            &data,
            vb_storage::MAGIC_BLOB,
            1024,
        );
        if let Err(error) = result {
            assert_known_journal_error(error)?;
        }

        let result = vb_storage::decode_record::<vb_storage::JournalEvent>(
            &data,
            0x0000_0000,
            1024,
        );
        if let Err(error) = result {
            assert_known_journal_error(error)?;
        }

        let result = vb_storage::decode_record::<vb_storage::JournalEvent>(
            &data,
            0xFFFF_FFFF,
            1024,
        );
        if let Err(error) = result {
            assert_known_journal_error(error)?;
        }
    }
}

fn assert_known_journal_error(error: JournalError) -> Result<(), TestCaseError> {
    match error {
        JournalError::UnexpectedEof
        | JournalError::HeaderChecksumMismatch
        | JournalError::PayloadDigestMismatch
        | JournalError::PostcardEncodeFailed(_)
        | JournalError::PostcardDecodeFailed(_)
        | JournalError::InvalidEvent
        | JournalError::BadMagic { .. }
        | JournalError::PayloadTooLarge { .. }
        | JournalError::RecordKindFamilyMismatch { .. }
        | JournalError::RecordKindPayloadMismatch { .. }
        | JournalError::UnknownRecordKind { .. }
        | JournalError::UnsupportedSchemaVersion { .. }
        | JournalError::HeaderLengthMismatch { .. }
        | JournalError::SequenceOverflow
        | JournalError::WrongRun { .. }
        | JournalError::SequenceGap { .. }
        | JournalError::ReplayKeyMismatch { .. }
        | JournalError::ReplayEnvelopeSequenceMismatch { .. }
        | JournalError::Fjall(_)
        | JournalError::Encode(_)
        | JournalError::KeyCapacity
        | JournalError::DuplicateEvent { .. }
        | JournalError::DuplicateStagedKey { .. }
        | JournalError::AppendBeforeRetainedBaseline { .. }
        | JournalError::WriteLockPoisoned
        | JournalError::QueueCapacity
        | JournalError::QueueFull
        | JournalError::JournalBatchBytesExceeded { .. }
        | JournalError::BatchAborted
        | JournalError::QueueShutdown
        | JournalError::MigrationRequired { .. }
        | JournalError::MalformedKeyspaceRow { .. }
        | JournalError::ArtifactMalformed
        | JournalError::OwnedInputs(_)
        | JournalError::WorkflowReconstruction(_)
        | JournalError::CompiledIrReadback(_)
        | JournalError::AdmissionAllocationFailed(_)
        | JournalError::ArtifactChecksumMismatch
        | JournalError::InvalidGateCount { .. }
        | JournalError::MissingRequiredProofFlag { .. }
        | JournalError::ArtifactNotFound { .. }
        | JournalError::AdmissionRequired
        | JournalError::ArtifactInvalid { .. }
        | JournalError::InputTooLarge { .. }
        | JournalError::InputSchemaMismatch
        | JournalError::CapabilityDenied
        | JournalError::SecretUnavailable
        | JournalError::RunAlreadyExists
        | JournalError::InvalidRunId { .. }
        | JournalError::ActiveRunCapacityExceeded
        | JournalError::FrameAllocationFailed
        | JournalError::AdmissionJournalFailed
        | JournalError::IndexStatusStateCollision { .. }
        | JournalError::IndexRecordKeyMismatch { .. }
        | JournalError::StrictDurabilityFailed
        | JournalError::TooManyEvents { .. }
        | JournalError::ReplayAllocationFailed { .. }
        | JournalError::ClockUnavailable
        | JournalError::InvalidConfig { .. }
        | JournalError::UnsupportedReadOnly
        | JournalError::ProcessLockHeld { .. }
        | JournalError::ProcessLockIo { .. }
        | JournalError::ArtifactValidation(_)
        | JournalError::ArtifactActionRegistry(_)
        | JournalError::Trim(_)
        | JournalError::EmergencyDenyMarkerUnsupportedVersion { .. }
        | JournalError::EmergencyDenyMarkerMalformed
        | JournalError::ArtifactVersionIncompatible { .. } => Ok(()),
    }
}
