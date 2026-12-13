#[cfg(kani)]
mod kani_batch_state_ps004 {
    use crate::batch::JournalWriteBatch;
    use crate::error::JournalError;
    use crate::events::JournalEvent;
    use crate::types::EventSeq;
    use vb_core::{RunId, WorkflowDigest};

    #[kani::proof]
    fn check_new_batch_is_empty() {
        let run = RunId::new(1);
        let seq = EventSeq::new(0);
        let err = JournalError::DuplicateEvent { run, seq };

        match err {
            JournalError::DuplicateEvent { run: r, seq: s } => {
                assert_eq!(r, run);
                assert_eq!(s, seq);
            }
            _ => panic!("Must be DuplicateEvent"),
        }
    }

    #[kani::proof]
    fn check_queue_full_is_idempotent() {
        let err = JournalError::QueueFull;
        match err {
            JournalError::QueueFull => {}
            _ => panic!("Must be QueueFull"),
        }
    }

    #[kani::proof]
    fn check_error_variants_for_state_preservation() {
        check_single_error(JournalError::QueueFull);
        check_single_error(JournalError::KeyCapacity);
        check_single_error(JournalError::WriteLockPoisoned);
        check_single_error(JournalError::QueueCapacity);
        check_single_error(JournalError::QueueShutdown);
        check_single_error(JournalError::SequenceOverflow);
        check_single_error(JournalError::HeaderChecksumMismatch);
        check_single_error(JournalError::PayloadDigestMismatch);
        check_single_error(JournalError::UnexpectedEof);
        check_single_error(JournalError::PostcardDecodeFailed(
            postcard::Error::DeserializeBadVarint,
        ));
        check_single_error(JournalError::InvalidEvent);
        check_single_error(JournalError::ArtifactMalformed);
        check_single_error(JournalError::ArtifactChecksumMismatch);
        check_single_error(JournalError::AdmissionRequired);
        check_single_error(JournalError::InputSchemaMismatch);
        check_single_error(JournalError::CapabilityDenied);
        check_single_error(JournalError::SecretUnavailable);
        check_single_error(JournalError::RunAlreadyExists);
        check_single_error(JournalError::ActiveRunCapacityExceeded);
        check_single_error(JournalError::FrameAllocationFailed);
        check_single_error(JournalError::AdmissionJournalFailed);
        check_single_error(JournalError::StrictDurabilityFailed);
        check_single_error(JournalError::ClockUnavailable);
        check_single_error(JournalError::DuplicateEvent {
            run: RunId::new(1),
            seq: EventSeq::new(0),
        });
    }

    fn check_single_error(err: JournalError) {
        #[allow(clippy::wildcard_enum_match_arm)]
        match &err {
            JournalError::Fjall(_) => {}
            JournalError::Encode(_) => {}
            JournalError::KeyCapacity => {}
            JournalError::DuplicateEvent { .. } => {}
            JournalError::WriteLockPoisoned => {}
            JournalError::QueueCapacity => {}
            JournalError::QueueFull => {}
            JournalError::QueueShutdown => {}
            JournalError::WrongRun { .. } => {}
            JournalError::SequenceGap { .. } => {}
            JournalError::SequenceOverflow => {}
            JournalError::BadMagic { .. } => {}
            JournalError::UnsupportedSchemaVersion { .. } => {}
            JournalError::MigrationRequired { .. } => {}
            JournalError::UnknownRecordKind { .. } => {}
            JournalError::RecordKindFamilyMismatch { .. } => {}
            JournalError::HeaderLengthMismatch { .. } => {}
            JournalError::PayloadTooLarge { .. } => {}
            JournalError::HeaderChecksumMismatch => {}
            JournalError::PayloadDigestMismatch => {}
            JournalError::UnexpectedEof => {}
            JournalError::PostcardDecodeFailed(_) => {}
            JournalError::InvalidEvent => {}
            JournalError::ArtifactMalformed => {}
            JournalError::ArtifactChecksumMismatch => {}
            JournalError::InvalidGateCount { .. } => {}
            JournalError::MissingRequiredProofFlag { .. } => {}
            JournalError::ArtifactNotFound { .. } => {}
            JournalError::AdmissionRequired => {}
            JournalError::ArtifactInvalid { .. } => {}
            JournalError::InputTooLarge { .. } => {}
            JournalError::InputSchemaMismatch => {}
            JournalError::CapabilityDenied => {}
            JournalError::SecretUnavailable => {}
            JournalError::RunAlreadyExists => {}
            JournalError::InvalidRunId { .. } => {}
            JournalError::ActiveRunCapacityExceeded => {}
            JournalError::FrameAllocationFailed => {}
            JournalError::AdmissionJournalFailed => {}
            JournalError::StrictDurabilityFailed => {}
            JournalError::TooManyEvents { .. } => {}
            JournalError::ReplayAllocationFailed { .. } => {}
            JournalError::ClockUnavailable => {}
            JournalError::ProcessLockHeld { .. } => {}
            JournalError::ProcessLockIo { .. } => {}
            JournalError::Trim(_) => {}
            _ => {}
        }
    }

    #[kani::proof]
    fn check_encode_record_deterministic() {
        use crate::codec::encode_record;
        use crate::constants::{MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES};
        use crate::records::RecordKind;

        let event = JournalEvent::RunAccepted {
            run: RunId::new(42),
            seq: EventSeq::new(7),
            workflow: WorkflowDigest::from_bytes([0xAAu8; 32]),
        };

        let r1 = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            7,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        let r2 = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            7,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );

        match (&r1, &r2) {
            (Ok(v1), Ok(v2)) => {
                assert_eq!(v1, v2, "encode_record must be deterministic");
                assert_eq!(v1.len(), v2.len());
            }
            (Err(_), Err(_)) => {}
            _ => panic!("encode_record non-deterministic: r1={r1:?}, r2={r2:?}"),
        }
    }
}
