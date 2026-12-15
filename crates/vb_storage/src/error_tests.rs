#![forbid(unsafe_code)]
#[cfg(test)]
mod cases {
    use crate::JournalError;
    use crate::OwnedInputError;
    use crate::error::ArtifactInvalidSource;
    use crate::types::EventSeq;
    use std::path::PathBuf;
    use vb_core::WorkflowError;
    use vb_core::action::ActionRegistryError;
    use vb_core::{DiagnosticCode, RunId};
    use vb_validate::ValidationError;

    #[test]
    fn admission_required_variant_and_display() {
        let err = JournalError::AdmissionRequired;
        assert!(
            matches!(err, JournalError::AdmissionRequired),
            "variant must be AdmissionRequired"
        );
        let display = format!("{err}");
        assert!(
            display.contains("admission is required"),
            "Display must mention admission: {display}"
        );
        assert_eq!(err.diagnostic_code(), JournalError::ARTIFACT_MALFORMED_CODE,);
    }

    #[test]
    fn artifact_invalid_variant_and_fields() -> crate::test_assertions::TestResult {
        let source = ArtifactInvalidSource::PayloadDigestMismatch;
        let err = JournalError::ArtifactInvalid { source };
        match err {
            JournalError::ArtifactInvalid { source: got } => {
                check_assert_eq!(got, ArtifactInvalidSource::PayloadDigestMismatch);
            }
            other => return Err(format!("expected ArtifactInvalid, got {other:?}").into()),
        }
        Ok(())
    }

    #[test]
    fn artifact_invalid_display_format() {
        let source = ArtifactInvalidSource::PayloadDigestMismatch;
        let err = JournalError::ArtifactInvalid { source };
        let display = format!("{err}");
        assert!(
            display.contains("artifact invalid"),
            "Display must mention artifact invalid: {display}"
        );
        assert!(
            display.contains("PayloadDigestMismatch"),
            "Display must contain source variant: {display}"
        );
    }

    #[test]
    fn artifact_invalid_error_code() {
        let err = JournalError::ArtifactInvalid {
            source: ArtifactInvalidSource::PayloadDigestMismatch,
        };
        assert_eq!(err.diagnostic_code(), JournalError::ARTIFACT_MALFORMED_CODE,);
    }

    #[test]
    fn input_too_large_variant_and_fields() -> crate::test_assertions::TestResult {
        let err = JournalError::InputTooLarge {
            len: 1024,
            max: 512,
        };
        match err {
            JournalError::InputTooLarge { len, max } => {
                check_assert_eq!(len, 1024);
                check_assert_eq!(max, 512);
            }
            other => return Err(format!("expected InputTooLarge, got {other:?}").into()),
        }
        Ok(())
    }

    #[test]
    fn input_too_large_display_format() {
        let err = JournalError::InputTooLarge { len: 999, max: 100 };
        let display = format!("{err}");
        assert!(
            display.contains("input too large"),
            "Display must mention input too large: {display}"
        );
        assert!(
            display.contains("999") && display.contains("100"),
            "Display must contain both len and max: {display}"
        );
    }

    #[test]
    fn input_too_large_error_code() {
        let err = JournalError::InputTooLarge { len: 1, max: 0 };
        assert_eq!(err.diagnostic_code(), JournalError::ARTIFACT_MALFORMED_CODE,);
    }

    #[test]
    fn input_schema_mismatch_variant_and_display() {
        let err = JournalError::InputSchemaMismatch;
        assert!(
            matches!(err, JournalError::InputSchemaMismatch),
            "variant must be InputSchemaMismatch"
        );
        let display = format!("{err}");
        assert!(
            display.contains("schema mismatch"),
            "Display must mention schema mismatch: {display}"
        );
    }

    #[test]
    fn input_schema_mismatch_error_code() {
        let err = JournalError::InputSchemaMismatch;
        assert_eq!(err.diagnostic_code(), JournalError::ARTIFACT_MALFORMED_CODE,);
    }

    #[test]
    fn capability_denied_variant_and_display() {
        let err = JournalError::CapabilityDenied;
        assert!(
            matches!(err, JournalError::CapabilityDenied),
            "variant must be CapabilityDenied"
        );
        let display = format!("{err}");
        assert!(
            display.contains("capability denied"),
            "Display must mention capability denied: {display}"
        );
    }

    #[test]
    fn capability_denied_error_code() {
        let err = JournalError::CapabilityDenied;
        assert_eq!(err.diagnostic_code(), JournalError::ARTIFACT_MALFORMED_CODE,);
    }

    #[test]
    fn secret_unavailable_variant_and_display() {
        let err = JournalError::SecretUnavailable;
        assert!(
            matches!(err, JournalError::SecretUnavailable),
            "variant must be SecretUnavailable"
        );
        let display = format!("{err}");
        assert!(
            display.contains("secret unavailable"),
            "Display must mention secret unavailable: {display}"
        );
    }

    #[test]
    fn secret_unavailable_error_code() {
        let err = JournalError::SecretUnavailable;
        assert_eq!(err.diagnostic_code(), JournalError::ARTIFACT_MALFORMED_CODE,);
    }

    #[test]
    fn run_already_exists_variant_and_display() {
        let err = JournalError::RunAlreadyExists;
        assert!(
            matches!(err, JournalError::RunAlreadyExists),
            "variant must be RunAlreadyExists"
        );
        let display = format!("{err}");
        assert!(
            display.contains("run already exists"),
            "Display must mention run already exists: {display}"
        );
    }

    #[test]
    fn run_already_exists_error_code() {
        let err = JournalError::RunAlreadyExists;
        assert_eq!(err.diagnostic_code(), JournalError::ARTIFACT_MALFORMED_CODE,);
    }

    #[test]
    fn active_run_capacity_exceeded_variant_and_display() {
        let err = JournalError::ActiveRunCapacityExceeded;
        assert!(
            matches!(err, JournalError::ActiveRunCapacityExceeded),
            "variant must be ActiveRunCapacityExceeded"
        );
        let display = format!("{err}");
        assert!(
            display.contains("active run capacity exceeded"),
            "Display must mention capacity exceeded: {display}"
        );
    }

    #[test]
    fn active_run_capacity_exceeded_error_code() {
        let err = JournalError::ActiveRunCapacityExceeded;
        assert_eq!(err.diagnostic_code(), JournalError::ARTIFACT_MALFORMED_CODE,);
    }

    #[test]
    fn frame_allocation_failed_variant_and_display() {
        let err = JournalError::FrameAllocationFailed;
        assert!(
            matches!(err, JournalError::FrameAllocationFailed),
            "variant must be FrameAllocationFailed"
        );
        let display = format!("{err}");
        assert!(
            display.contains("frame allocation failed"),
            "Display must mention frame allocation failed: {display}"
        );
    }

    #[test]
    fn frame_allocation_failed_error_code() {
        let err = JournalError::FrameAllocationFailed;
        assert_eq!(err.diagnostic_code(), JournalError::ARTIFACT_MALFORMED_CODE,);
    }

    #[test]
    fn admission_journal_failed_variant_and_display() {
        let err = JournalError::AdmissionJournalFailed;
        assert!(
            matches!(err, JournalError::AdmissionJournalFailed),
            "variant must be AdmissionJournalFailed"
        );
        let display = format!("{err}");
        assert!(
            display.contains("admission journal failed"),
            "Display must mention admission journal failed: {display}"
        );
    }

    #[test]
    fn admission_journal_failed_error_code() {
        let err = JournalError::AdmissionJournalFailed;
        assert_eq!(err.diagnostic_code(), JournalError::ARTIFACT_MALFORMED_CODE,);
    }

    #[test]
    fn too_many_events_variant_and_fields() -> crate::test_assertions::TestResult {
        let run = RunId::new(42);
        let err = JournalError::TooManyEvents {
            run,
            limit: 100,
            observed: 200,
        };
        match err {
            JournalError::TooManyEvents {
                run: got_run,
                limit: got_limit,
                observed: got_observed,
            } => {
                check_assert_eq!(got_run, RunId::new(42));
                check_assert_eq!(got_limit, 100);
                check_assert_eq!(got_observed, 200);
            }
            other => return Err(format!("expected TooManyEvents, got {other:?}").into()),
        }
        Ok(())
    }

    #[test]
    fn too_many_events_display_format() {
        let run = RunId::new(7);
        let err = JournalError::TooManyEvents {
            run,
            limit: 50,
            observed: 150,
        };
        let display = format!("{err}");
        assert!(
            display.contains("exceeded event limit"),
            "Display must mention exceeded event limit: {display}"
        );
        assert!(
            display.contains("observed") && display.contains("limit"),
            "Display must contain observed and limit: {display}"
        );
    }

    #[test]
    fn too_many_events_error_code() {
        let err = JournalError::TooManyEvents {
            run: RunId::new(1),
            limit: 10,
            observed: 20,
        };
        assert_eq!(err.diagnostic_code(), JournalError::TOO_MANY_EVENTS_CODE,);
        assert_eq!(
            JournalError::TOO_MANY_EVENTS_CODE,
            DiagnosticCode::new(0x401E),
        );
    }

    #[test]
    fn replay_allocation_failed_variant_and_fields() -> crate::test_assertions::TestResult {
        let run = RunId::new(99);
        let err = JournalError::ReplayAllocationFailed {
            run,
            requested: 1024,
        };
        match err {
            JournalError::ReplayAllocationFailed {
                run: got_run,
                requested: got_requested,
            } => {
                check_assert_eq!(got_run, RunId::new(99));
                check_assert_eq!(got_requested, 1024);
            }
            other => return Err(format!("expected ReplayAllocationFailed, got {other:?}").into()),
        }
        Ok(())
    }

    #[test]
    fn replay_allocation_failed_display_format() {
        let run = RunId::new(3);
        let err = JournalError::ReplayAllocationFailed {
            run,
            requested: 500,
        };
        let display = format!("{err}");
        assert!(
            display.contains("allocation failed"),
            "Display must mention allocation failed: {display}"
        );
        assert!(
            display.contains("requested"),
            "Display must mention requested: {display}"
        );
    }

    #[test]
    fn replay_allocation_failed_error_code() {
        let err = JournalError::ReplayAllocationFailed {
            run: RunId::new(1),
            requested: 10,
        };
        assert_eq!(
            err.diagnostic_code(),
            JournalError::REPLAY_ALLOCATION_FAILED_CODE,
        );
        assert_eq!(
            JournalError::REPLAY_ALLOCATION_FAILED_CODE,
            DiagnosticCode::new(0x401F),
        );
    }

    #[test]
    fn clock_unavailable_variant_and_display() {
        let err = JournalError::ClockUnavailable;
        assert!(
            matches!(err, JournalError::ClockUnavailable),
            "variant must be ClockUnavailable"
        );
        let display = format!("{err}");
        assert!(
            display.contains("clock unavailable"),
            "Display must mention clock unavailable: {display}"
        );
    }

    #[test]
    fn clock_unavailable_error_code() {
        let err = JournalError::ClockUnavailable;
        assert_eq!(err.diagnostic_code(), JournalError::ARTIFACT_MALFORMED_CODE,);
    }

    #[test]
    fn invalid_gate_count_variant_and_fields() -> crate::test_assertions::TestResult {
        let err = JournalError::InvalidGateCount { found: 42 };
        match err {
            JournalError::InvalidGateCount { found } => {
                check_assert_eq!(found, 42);
            }
            other => return Err(format!("expected InvalidGateCount, got {other:?}").into()),
        }
        Ok(())
    }

    #[test]
    fn invalid_gate_count_display_format() {
        let err = JournalError::InvalidGateCount { found: 7 };
        let display = format!("{err}");
        assert!(
            display.contains("invalid gate count"),
            "Display must mention invalid gate count: {display}"
        );
        assert!(
            display.contains("7"),
            "Display must contain the found value: {display}"
        );
    }

    #[test]
    fn invalid_gate_count_error_code() {
        let err = JournalError::InvalidGateCount { found: 1 };
        assert_eq!(err.diagnostic_code(), JournalError::INVALID_GATE_COUNT_CODE,);
        assert_eq!(
            JournalError::INVALID_GATE_COUNT_CODE,
            DiagnosticCode::new(0x401C),
        );
    }

    #[test]
    fn missing_required_proof_flag_variant_and_fields() -> crate::test_assertions::TestResult {
        let err = JournalError::MissingRequiredProofFlag {
            flag: "contract_seal",
        };
        match err {
            JournalError::MissingRequiredProofFlag { flag } => {
                check_assert_eq!(flag, "contract_seal");
            }
            other => return Err(format!("expected MissingRequiredProofFlag, got {other:?}").into()),
        }
        Ok(())
    }

    #[test]
    fn missing_required_proof_flag_display_format() {
        let err = JournalError::MissingRequiredProofFlag {
            flag: "integrity_chain",
        };
        let display = format!("{err}");
        assert!(
            display.contains("missing required proof flag"),
            "Display must mention missing required proof flag: {display}"
        );
        assert!(
            display.contains("integrity_chain"),
            "Display must contain the flag name: {display}"
        );
    }

    #[test]
    fn missing_required_proof_flag_error_code() {
        let err = JournalError::MissingRequiredProofFlag { flag: "test_flag" };
        assert_eq!(
            err.diagnostic_code(),
            JournalError::MISSING_REQUIRED_PROOF_FLAG_CODE,
        );
        assert_eq!(
            JournalError::MISSING_REQUIRED_PROOF_FLAG_CODE,
            DiagnosticCode::new(0x401D),
        );
    }

    #[test]
    fn key_capacity_variant_and_display() {
        let err = JournalError::KeyCapacity;
        assert!(
            matches!(err, JournalError::KeyCapacity),
            "variant must be KeyCapacity"
        );
        let display = format!("{err}");
        assert!(
            display.contains("journal key capacity exceeded"),
            "Display must mention key capacity: {display}"
        );
    }

    #[test]
    fn key_capacity_error_code() {
        let err = JournalError::KeyCapacity;
        assert_eq!(err.diagnostic_code(), JournalError::KEY_CAPACITY_CODE,);
        assert_eq!(JournalError::KEY_CAPACITY_CODE, DiagnosticCode::new(0x4003),);
    }

    #[test]
    fn write_lock_poisoned_variant_and_display() {
        let err = JournalError::WriteLockPoisoned;
        assert!(
            matches!(err, JournalError::WriteLockPoisoned),
            "variant must be WriteLockPoisoned"
        );
        let display = format!("{err}");
        assert!(
            display.contains("journal write lock is poisoned"),
            "Display must mention poisoned write lock: {display}"
        );
    }

    #[test]
    fn write_lock_poisoned_error_code() {
        let err = JournalError::WriteLockPoisoned;
        assert_eq!(
            err.diagnostic_code(),
            JournalError::WRITE_LOCK_POISONED_CODE,
        );
        assert_eq!(
            JournalError::WRITE_LOCK_POISONED_CODE,
            DiagnosticCode::new(0x4005),
        );
    }

    #[test]
    fn queue_capacity_variant_and_display() {
        let err = JournalError::QueueCapacity;
        assert!(
            matches!(err, JournalError::QueueCapacity),
            "variant must be QueueCapacity"
        );
        let display = format!("{err}");
        assert!(
            display.contains("journal writer queue capacity must be non-zero"),
            "Display must mention queue capacity: {display}"
        );
    }

    #[test]
    fn queue_capacity_error_code() {
        let err = JournalError::QueueCapacity;
        assert_eq!(err.diagnostic_code(), JournalError::QUEUE_CAPACITY_CODE,);
        assert_eq!(
            JournalError::QUEUE_CAPACITY_CODE,
            DiagnosticCode::new(0x4006),
        );
    }

    #[test]
    fn queue_full_variant_and_display() {
        let err = JournalError::QueueFull;
        assert!(
            matches!(err, JournalError::QueueFull),
            "variant must be QueueFull"
        );
        let display = format!("{err}");
        assert!(
            display.contains("journal writer queue is full"),
            "Display must mention queue full: {display}"
        );
    }

    #[test]
    fn queue_full_error_code() {
        let err = JournalError::QueueFull;
        assert_eq!(err.diagnostic_code(), JournalError::QUEUE_FULL_CODE,);
        assert_eq!(JournalError::QUEUE_FULL_CODE, DiagnosticCode::new(0x4007),);
    }

    #[test]
    fn queue_shutdown_variant_and_display() {
        let err = JournalError::QueueShutdown;
        assert!(
            matches!(err, JournalError::QueueShutdown),
            "variant must be QueueShutdown"
        );
        let display = format!("{err}");
        assert!(
            display.contains("journal writer queue is shut down"),
            "Display must mention queue shutdown: {display}"
        );
    }

    #[test]
    fn queue_shutdown_error_code() {
        let err = JournalError::QueueShutdown;
        assert_eq!(err.diagnostic_code(), JournalError::QUEUE_SHUTDOWN_CODE,);
        assert_eq!(
            JournalError::QUEUE_SHUTDOWN_CODE,
            DiagnosticCode::new(0x4016),
        );
    }

    #[test]
    fn sequence_overflow_variant_and_display() {
        let err = JournalError::SequenceOverflow;
        assert!(
            matches!(err, JournalError::SequenceOverflow),
            "variant must be SequenceOverflow"
        );
        let display = format!("{err}");
        assert!(
            display.contains("journal event sequence overflow"),
            "Display must mention sequence overflow: {display}"
        );
    }

    #[test]
    fn sequence_overflow_error_code() {
        let err = JournalError::SequenceOverflow;
        assert_eq!(err.diagnostic_code(), JournalError::SEQUENCE_OVERFLOW_CODE,);
        assert_eq!(
            JournalError::SEQUENCE_OVERFLOW_CODE,
            DiagnosticCode::new(0x400A),
        );
    }

    #[test]
    fn invalid_event_variant_and_display() {
        let err = JournalError::InvalidEvent;
        assert!(
            matches!(err, JournalError::InvalidEvent),
            "variant must be InvalidEvent"
        );
        let display = format!("{err}");
        assert!(
            display.contains("semantically invalid"),
            "Display must mention semantic invalidity: {display}"
        );
    }

    #[test]
    fn invalid_event_error_code() {
        let err = JournalError::InvalidEvent;
        assert_eq!(err.diagnostic_code(), JournalError::INVALID_EVENT_CODE,);
        assert_eq!(
            JournalError::INVALID_EVENT_CODE,
            DiagnosticCode::new(0x4020),
        );
    }

    #[test]
    fn artifact_malformed_variant_and_display() {
        let err = JournalError::ArtifactMalformed;
        assert!(
            matches!(err, JournalError::ArtifactMalformed),
            "variant must be ArtifactMalformed"
        );
        let display = format!("{err}");
        assert!(
            display.contains("artifact structure validation failed"),
            "Display must mention artifact structure validation: {display}"
        );
    }

    #[test]
    fn artifact_malformed_error_code() {
        let err = JournalError::ArtifactMalformed;
        assert_eq!(err.diagnostic_code(), JournalError::ARTIFACT_MALFORMED_CODE,);
        assert_eq!(
            JournalError::ARTIFACT_MALFORMED_CODE,
            DiagnosticCode::new(0x4017),
        );
    }

    #[test]
    fn artifact_checksum_mismatch_variant_and_display() {
        let err = JournalError::ArtifactChecksumMismatch;
        assert!(
            matches!(err, JournalError::ArtifactChecksumMismatch),
            "variant must be ArtifactChecksumMismatch"
        );
        let display = format!("{err}");
        assert!(
            display.contains("artifact checksum mismatch"),
            "Display must mention artifact checksum mismatch: {display}"
        );
    }

    #[test]
    fn artifact_checksum_mismatch_error_code() {
        let err = JournalError::ArtifactChecksumMismatch;
        assert_eq!(
            err.diagnostic_code(),
            JournalError::ARTIFACT_CHECKSUM_MISMATCH_CODE,
        );
        assert_eq!(
            JournalError::ARTIFACT_CHECKSUM_MISMATCH_CODE,
            DiagnosticCode::new(0x4018),
        );
    }

    #[test]
    fn invalid_run_id_variant_and_fields() -> crate::test_assertions::TestResult {
        let err = JournalError::InvalidRunId { run: RunId::new(7) };
        match err {
            JournalError::InvalidRunId { run } => {
                check_assert_eq!(run, RunId::new(7));
            }
            other => return Err(format!("expected InvalidRunId, got {other:?}").into()),
        }
        Ok(())
    }

    #[test]
    fn invalid_run_id_display_format() {
        let err = JournalError::InvalidRunId { run: RunId::new(7) };
        let display = format!("{err}");
        assert!(
            display.contains("invalid run identifier"),
            "Display must mention invalid run identifier: {display}"
        );
    }

    #[test]
    fn invalid_run_id_error_code() {
        let err = JournalError::InvalidRunId { run: RunId::new(1) };
        assert_eq!(err.diagnostic_code(), JournalError::INVALID_RUN_ID_CODE,);
        assert_eq!(
            JournalError::INVALID_RUN_ID_CODE,
            DiagnosticCode::new(0x4021),
        );
    }

    #[test]
    fn strict_durability_failed_variant_and_display() {
        let err = JournalError::StrictDurabilityFailed;
        assert!(
            matches!(err, JournalError::StrictDurabilityFailed),
            "variant must be StrictDurabilityFailed"
        );
        let display = format!("{err}");
        assert!(
            display.contains("strict durability failed"),
            "Display must mention strict durability: {display}"
        );
    }

    #[test]
    fn strict_durability_failed_error_code() {
        let err = JournalError::StrictDurabilityFailed;
        assert_eq!(err.diagnostic_code(), JournalError::ARTIFACT_MALFORMED_CODE,);
        assert_eq!(
            JournalError::ARTIFACT_MALFORMED_CODE,
            DiagnosticCode::new(0x4017),
        );
    }

    #[test]
    fn process_lock_held_variant_and_fields() -> crate::test_assertions::TestResult {
        let err = JournalError::ProcessLockHeld {
            path: PathBuf::from("/tmp/vb-test-process.lock").into_boxed_path(),
            source: rustix::io::Errno::WOULDBLOCK,
            holder_pid: Some(4242),
        };
        match err {
            JournalError::ProcessLockHeld {
                path,
                source,
                holder_pid,
            } => {
                check_assert_eq!(
                    path,
                    PathBuf::from("/tmp/vb-test-process.lock").into_boxed_path()
                );
                check_condition!(matches!(source, rustix::io::Errno::WOULDBLOCK));
                check_assert_eq!(holder_pid, Some(4242));
            }
            other => return Err(format!("expected ProcessLockHeld, got {other:?}").into()),
        }
        Ok(())
    }

    #[test]
    fn process_lock_held_display_format() {
        let err = JournalError::ProcessLockHeld {
            path: PathBuf::from("/tmp/vb-test-process.lock").into_boxed_path(),
            source: rustix::io::Errno::WOULDBLOCK,
            holder_pid: Some(4242),
        };
        let display = format!("{err}");
        assert!(
            display.contains("process lock held by another process"),
            "Display must mention process lock held: {display}"
        );
        assert!(
            display.contains("4242"),
            "Display must contain the holder pid: {display}"
        );
        assert!(
            display.contains("/tmp/vb-test-process.lock"),
            "Display must contain the lock path: {display}"
        );
    }

    #[test]
    fn process_lock_held_error_code() {
        let err = JournalError::ProcessLockHeld {
            path: PathBuf::from("/tmp/vb-test-process.lock").into_boxed_path(),
            source: rustix::io::Errno::WOULDBLOCK,
            holder_pid: None,
        };
        assert_eq!(err.diagnostic_code(), JournalError::PROCESS_LOCK_HELD_CODE,);
        assert_eq!(
            JournalError::PROCESS_LOCK_HELD_CODE,
            DiagnosticCode::new(0x401A),
        );
    }

    #[test]
    fn process_lock_io_variant_and_fields() -> crate::test_assertions::TestResult {
        let err = JournalError::ProcessLockIo {
            path: PathBuf::from("/tmp/vb-test-process.lock").into_boxed_path(),
            source: std::io::Error::new(std::io::ErrorKind::NotFound, "test lock file missing"),
        };
        match err {
            JournalError::ProcessLockIo { path, source } => {
                check_assert_eq!(
                    path,
                    PathBuf::from("/tmp/vb-test-process.lock").into_boxed_path()
                );
                check_assert_eq!(source.kind(), std::io::ErrorKind::NotFound);
            }
            other => return Err(format!("expected ProcessLockIo, got {other:?}").into()),
        }
        Ok(())
    }

    #[test]
    fn process_lock_io_display_format() {
        let err = JournalError::ProcessLockIo {
            path: PathBuf::from("/tmp/vb-test-process.lock").into_boxed_path(),
            source: std::io::Error::new(std::io::ErrorKind::NotFound, "test lock file missing"),
        };
        let display = format!("{err}");
        assert!(
            display.contains("process lock I/O error"),
            "Display must mention process lock I/O error: {display}"
        );
        assert!(
            display.contains("/tmp/vb-test-process.lock"),
            "Display must contain the lock path: {display}"
        );
    }

    #[test]
    fn process_lock_io_error_code() {
        let err = JournalError::ProcessLockIo {
            path: PathBuf::from("/tmp/vb-test-process.lock").into_boxed_path(),
            source: std::io::Error::new(std::io::ErrorKind::NotFound, "test"),
        };
        assert_eq!(err.diagnostic_code(), JournalError::PROCESS_LOCK_IO_CODE,);
        assert_eq!(
            JournalError::PROCESS_LOCK_IO_CODE,
            DiagnosticCode::new(0x401B),
        );
    }

    include!("error_tests/remaining_variants.rs");
}
