#![no_main]

use libfuzzer_sys::fuzz_target;

fn check_remainder<T>(data: &[u8], decoded: postcard::Result<(T, &[u8])>) {
    if let Ok((_, remaining)) = decoded {
        assert!(data.ends_with(remaining));
    }
}

fuzz_target!(|data: &[u8]| {
    // Reach payload readers even when the outer checksums do not match.
    if data.len() <= 4096 {
        check_remainder(
            data,
            postcard::take_from_bytes::<vb_storage::JournalEvent>(data),
        );
        check_remainder(
            data,
            postcard::take_from_bytes::<vb_storage::RunHeaderRecord>(data),
        );
        check_remainder(
            data,
            postcard::take_from_bytes::<vb_storage::RunInputsRecord>(data),
        );
        check_remainder(
            data,
            postcard::take_from_bytes::<vb_storage::IndexActionRecord>(data),
        );
        check_remainder(
            data,
            postcard::take_from_bytes::<vb_storage::IndexWorkflowRecord>(data),
        );
        check_remainder(
            data,
            postcard::take_from_bytes::<vb_storage::IndexStatusRecord>(data),
        );
        check_remainder(
            data,
            postcard::take_from_bytes::<vb_storage::CompiledIrRecord>(data),
        );
        check_remainder(
            data,
            postcard::take_from_bytes::<vb_storage::WorkflowSourceRecord>(data),
        );
        check_remainder(
            data,
            postcard::take_from_bytes::<vb_storage::BlobRecord>(data),
        );
    }
    if let Ok(key) = vb_storage::keys::decode_storage_key(data) {
        let encoded = vb_storage::keys::encode_key(key);
        assert!(encoded.is_ok_and(|bytes| bytes == data));
    }
    let max_payload_len: u32 = 4096;
    if let Ok((header, event)) =
        vb_storage::decode_journal_event(data, vb_storage::MAGIC_JOURNAL_EVENT, max_payload_len)
    {
        assert_eq!(event.seq().get(), header.sequence);
        assert!(event.is_valid());
    }

    let result = vb_storage::decode_record::<vb_storage::JournalEvent>(
        data,
        vb_storage::MAGIC_JOURNAL_EVENT,
        max_payload_len,
    );

    match result {
        Ok((_, event)) => {
            assert!(event.is_valid(), "decoded event must be structurally valid");

            if matches!(event.record_kind(), vb_storage::RecordKind::RunKilled) {
                assert!(
                    event.run_id().get() != 0,
                    "RunKilled run_id must be non-zero"
                );
                assert!(
                    event.seq().get() != u64::MAX,
                    "RunKilled seq must not be overflow"
                );
                assert_ne!(
                    event.attempt(),
                    Some(0),
                    "RunKilled attempt must not be zero if present"
                );
            }
        }
        Err(error) => {
            assert_typed_journal_error(error);
        }
    }

    for magic in [
        vb_storage::MAGIC_JOURNAL_EVENT,
        vb_storage::MAGIC_BLOB,
        vb_storage::MAGIC_COMPILED_ARTIFACT,
        vb_storage::MAGIC_SNAPSHOT,
        vb_storage::MAGIC_WORKFLOW_SOURCE,
        vb_storage::MAGIC_INDEX_RECORD,
        0xFFFF_FFFFu32,
        0x0000_0000u32,
    ] {
        for payload_limit in [0u32, 1u32, 64u32, 1024u32, 4096u32, u32::MAX] {
            match vb_storage::decode_record::<vb_storage::JournalEvent>(data, magic, payload_limit)
            {
                Ok(_) => {}
                Err(error) => assert_typed_journal_error(error),
            }
        }
    }

    match vb_storage::decode_record_header(data, vb_storage::MAGIC_JOURNAL_EVENT, max_payload_len) {
        Ok(_) => {}
        Err(error) => assert_typed_journal_error(error),
    }

    for truncation in 0..data.len().min(64) {
        let Some(prefix) = data.get(..truncation) else {
            return;
        };
        match vb_storage::decode_record::<vb_storage::JournalEvent>(
            prefix,
            vb_storage::MAGIC_JOURNAL_EVENT,
            max_payload_len,
        ) {
            Ok(_) => {}
            Err(error) => assert_typed_journal_error(error),
        }
    }
});

fn assert_typed_journal_error(error: vb_storage::JournalError) {
    use vb_storage::JournalError;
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
        | JournalError::ArtifactVersionIncompatible { .. } => {}
    }
}
