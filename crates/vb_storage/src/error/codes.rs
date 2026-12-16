use crate::error::JournalError;
use vb_core::{DiagnosticCode, HasSymbolicCode, SymbolicCode};

impl JournalError {
    pub const FJALL_CODE: DiagnosticCode = DiagnosticCode::new(0x4001);
    pub const ENCODE_CODE: DiagnosticCode = DiagnosticCode::new(0x4002);
    pub const KEY_CAPACITY_CODE: DiagnosticCode = DiagnosticCode::new(0x4003);
    pub const DUPLICATE_EVENT_CODE: DiagnosticCode = DiagnosticCode::new(0x4004);
    pub const DUPLICATE_STAGED_KEY_CODE: DiagnosticCode = DiagnosticCode::new(0x4023);
    pub const BATCH_ABORTED_CODE: DiagnosticCode = DiagnosticCode::new(0x4024);
    pub const WRITE_LOCK_POISONED_CODE: DiagnosticCode = DiagnosticCode::new(0x4005);
    pub const QUEUE_CAPACITY_CODE: DiagnosticCode = DiagnosticCode::new(0x4006);
    pub const QUEUE_FULL_CODE: DiagnosticCode = DiagnosticCode::new(0x4007);
    pub const QUEUE_SHUTDOWN_CODE: DiagnosticCode = DiagnosticCode::new(0x4016);
    pub const WRONG_RUN_CODE: DiagnosticCode = DiagnosticCode::new(0x4008);
    pub const SEQUENCE_GAP_CODE: DiagnosticCode = DiagnosticCode::new(0x4009);
    pub const SEQUENCE_OVERFLOW_CODE: DiagnosticCode = DiagnosticCode::new(0x400A);
    pub const BAD_MAGIC_CODE: DiagnosticCode = DiagnosticCode::new(0x400B);
    pub const UNSUPPORTED_SCHEMA_VERSION_CODE: DiagnosticCode = DiagnosticCode::new(0x400C);
    pub const MIGRATION_REQUIRED_CODE: DiagnosticCode = DiagnosticCode::new(0x400D);
    pub const UNKNOWN_RECORD_KIND_CODE: DiagnosticCode = DiagnosticCode::new(0x400E);
    pub const RECORD_KIND_FAMILY_MISMATCH_CODE: DiagnosticCode = DiagnosticCode::new(0x400F);
    pub const HEADER_LENGTH_MISMATCH_CODE: DiagnosticCode = DiagnosticCode::new(0x4010);
    pub const PAYLOAD_TOO_LARGE_CODE: DiagnosticCode = DiagnosticCode::new(0x4011);
    pub const HEADER_CHECKSUM_MISMATCH_CODE: DiagnosticCode = DiagnosticCode::new(0x4012);
    pub const PAYLOAD_DIGEST_MISMATCH_CODE: DiagnosticCode = DiagnosticCode::new(0x4013);
    pub const UNEXPECTED_EOF_CODE: DiagnosticCode = DiagnosticCode::new(0x4014);
    pub const POSTCARD_DECODE_FAILED_CODE: DiagnosticCode = DiagnosticCode::new(0x4015);
    pub const INVALID_EVENT_CODE: DiagnosticCode = DiagnosticCode::new(0x4020);
    pub const ARTIFACT_MALFORMED_CODE: DiagnosticCode = DiagnosticCode::new(0x4017);
    pub const ARTIFACT_CHECKSUM_MISMATCH_CODE: DiagnosticCode = DiagnosticCode::new(0x4018);
    pub const INVALID_GATE_COUNT_CODE: DiagnosticCode = DiagnosticCode::new(0x401C);
    pub const MISSING_REQUIRED_PROOF_FLAG_CODE: DiagnosticCode = DiagnosticCode::new(0x401D);
    pub const ARTIFACT_NOT_FOUND_CODE: DiagnosticCode = DiagnosticCode::new(0x4019);
    pub const PROCESS_LOCK_HELD_CODE: DiagnosticCode = DiagnosticCode::new(0x401A);
    pub const PROCESS_LOCK_IO_CODE: DiagnosticCode = DiagnosticCode::new(0x401B);
    pub const TOO_MANY_EVENTS_CODE: DiagnosticCode = DiagnosticCode::new(0x401E);
    pub const REPLAY_ALLOCATION_FAILED_CODE: DiagnosticCode = DiagnosticCode::new(0x401F);
    pub const INVALID_RUN_ID_CODE: DiagnosticCode = DiagnosticCode::new(0x4021);
    pub const JOURNAL_BATCH_BYTES_EXCEEDED_CODE: DiagnosticCode = DiagnosticCode::new(0x4022);
    pub const REPLAY_KEY_MISMATCH_CODE: DiagnosticCode = DiagnosticCode::new(0x4040);
    pub const REPLAY_ENVELOPE_SEQUENCE_MISMATCH_CODE: DiagnosticCode = DiagnosticCode::new(0x4041);

    pub const EMERGENCY_DENY_UNSUPPORTED_VERSION_CODE: DiagnosticCode = DiagnosticCode::new(0x4042);
    pub const EMERGENCY_DENY_MALFORMED_CODE: DiagnosticCode = DiagnosticCode::new(0x4043);
    pub const APPEND_BEFORE_RETAINED_BASELINE_CODE: DiagnosticCode = DiagnosticCode::new(0x4044);

    pub const INVALID_CONFIG_CODE: DiagnosticCode = DiagnosticCode::new(0x4033);
    pub const UNSUPPORTED_READ_ONLY_CODE: DiagnosticCode = DiagnosticCode::new(0x4034);
    pub const POSTCARD_ENCODE_FAILED_CODE: DiagnosticCode = DiagnosticCode::new(0x4032);
    pub const MALFORMED_KEYSPACE_ROW_CODE: DiagnosticCode = DiagnosticCode::new(0x4030);

    #[must_use]
    pub const fn diagnostic_code(&self) -> DiagnosticCode {
        match self {
            Self::Fjall(_) => Self::FJALL_CODE,
            Self::Encode(_) => Self::ENCODE_CODE,
            Self::KeyCapacity => Self::KEY_CAPACITY_CODE,
            Self::DuplicateEvent { .. } => Self::DUPLICATE_EVENT_CODE,
            Self::DuplicateStagedKey { .. } => Self::DUPLICATE_STAGED_KEY_CODE,
            Self::AppendBeforeRetainedBaseline { .. } => Self::APPEND_BEFORE_RETAINED_BASELINE_CODE,
            Self::WriteLockPoisoned => Self::WRITE_LOCK_POISONED_CODE,
            Self::QueueCapacity => Self::QUEUE_CAPACITY_CODE,
            Self::QueueFull => Self::QUEUE_FULL_CODE,
            Self::QueueShutdown => Self::QUEUE_SHUTDOWN_CODE,
            Self::WrongRun { .. } => Self::WRONG_RUN_CODE,
            Self::SequenceGap { .. } => Self::SEQUENCE_GAP_CODE,
            Self::ReplayKeyMismatch { .. } => Self::REPLAY_KEY_MISMATCH_CODE,
            Self::ReplayEnvelopeSequenceMismatch { .. } => {
                Self::REPLAY_ENVELOPE_SEQUENCE_MISMATCH_CODE
            }
            Self::SequenceOverflow => Self::SEQUENCE_OVERFLOW_CODE,
            Self::BadMagic { .. } => Self::BAD_MAGIC_CODE,
            Self::UnsupportedSchemaVersion { .. } => Self::UNSUPPORTED_SCHEMA_VERSION_CODE,
            Self::MigrationRequired { .. } => Self::MIGRATION_REQUIRED_CODE,
            Self::UnknownRecordKind { .. } => Self::UNKNOWN_RECORD_KIND_CODE,
            Self::RecordKindFamilyMismatch { .. } => Self::RECORD_KIND_FAMILY_MISMATCH_CODE,
            Self::RecordKindPayloadMismatch { .. } => Self::INVALID_EVENT_CODE,
            Self::HeaderLengthMismatch { .. } => Self::HEADER_LENGTH_MISMATCH_CODE,
            Self::PayloadTooLarge { .. } => Self::PAYLOAD_TOO_LARGE_CODE,
            Self::HeaderChecksumMismatch => Self::HEADER_CHECKSUM_MISMATCH_CODE,
            Self::PayloadDigestMismatch => Self::PAYLOAD_DIGEST_MISMATCH_CODE,
            Self::UnexpectedEof => Self::UNEXPECTED_EOF_CODE,
            Self::PostcardDecodeFailed(_) => Self::POSTCARD_DECODE_FAILED_CODE,
            Self::PostcardEncodeFailed(_) => Self::POSTCARD_ENCODE_FAILED_CODE,
            Self::InvalidEvent => Self::INVALID_EVENT_CODE,
            Self::ArtifactMalformed | Self::OwnedInputs(_) => Self::ARTIFACT_MALFORMED_CODE,
            Self::ArtifactValidation(_) | Self::ArtifactActionRegistry(_) => {
                Self::ARTIFACT_MALFORMED_CODE
            }
            Self::WorkflowReconstruction(_) => Self::ARTIFACT_MALFORMED_CODE,
            Self::CompiledIrReadback(_) => Self::ARTIFACT_MALFORMED_CODE,
            Self::AdmissionAllocationFailed(_) => Self::ARTIFACT_MALFORMED_CODE,
            Self::ArtifactChecksumMismatch => Self::ARTIFACT_CHECKSUM_MISMATCH_CODE,
            Self::InvalidGateCount { .. } => Self::INVALID_GATE_COUNT_CODE,
            Self::MissingRequiredProofFlag { .. } => Self::MISSING_REQUIRED_PROOF_FLAG_CODE,
            Self::ArtifactNotFound { .. } => Self::ARTIFACT_NOT_FOUND_CODE,
            Self::AdmissionRequired
            | Self::ArtifactInvalid { .. }
            | Self::InputTooLarge { .. }
            | Self::InputSchemaMismatch
            | Self::CapabilityDenied
            | Self::SecretUnavailable
            | Self::RunAlreadyExists
            | Self::ActiveRunCapacityExceeded
            | Self::FrameAllocationFailed
            | Self::AdmissionJournalFailed
            | Self::StrictDurabilityFailed
            | Self::ArtifactVersionIncompatible { .. }
            | Self::ClockUnavailable => Self::ARTIFACT_MALFORMED_CODE,
            Self::TooManyEvents { .. } => Self::TOO_MANY_EVENTS_CODE,
            Self::ReplayAllocationFailed { .. } => Self::REPLAY_ALLOCATION_FAILED_CODE,
            Self::ProcessLockHeld { .. } => Self::PROCESS_LOCK_HELD_CODE,
            Self::ProcessLockIo { .. } => Self::PROCESS_LOCK_IO_CODE,
            Self::Trim(inner) => inner.diagnostic_code(),
            Self::InvalidRunId { .. } => Self::INVALID_RUN_ID_CODE,
            Self::InvalidConfig { .. } => Self::INVALID_CONFIG_CODE,
            Self::UnsupportedReadOnly => Self::UNSUPPORTED_READ_ONLY_CODE,
            Self::MalformedKeyspaceRow { .. } => Self::MALFORMED_KEYSPACE_ROW_CODE,
            Self::JournalBatchBytesExceeded { .. } => Self::JOURNAL_BATCH_BYTES_EXCEEDED_CODE,
            Self::BatchAborted => Self::BATCH_ABORTED_CODE,
            Self::IndexStatusStateCollision { .. } | Self::IndexRecordKeyMismatch { .. } => {
                Self::ARTIFACT_MALFORMED_CODE
            }
            Self::EmergencyDenyMarkerUnsupportedVersion { .. } => {
                Self::EMERGENCY_DENY_UNSUPPORTED_VERSION_CODE
            }
            Self::EmergencyDenyMarkerMalformed => Self::EMERGENCY_DENY_MALFORMED_CODE,
        }
    }

    #[must_use]
    pub fn symbolic_code(&self) -> SymbolicCode {
        if let Self::Trim(inner) = self {
            return inner
                .diagnostic_code()
                .symbolic_code()
                .unwrap_or(SymbolicCode::INTERNAL_INVARIANT);
        }
        let s: &'static str = match self {
            Self::Fjall(_) => "FJALL_ERROR",
            Self::Encode(_) => "JOURNAL_ENCODE_FAILED",
            Self::KeyCapacity => "JOURNAL_KEY_CAPACITY",
            Self::DuplicateEvent { .. } => "DUPLICATE_EVENT",
            Self::DuplicateStagedKey { .. } => "JOURNAL_DUPLICATE_STAGED_KEY",
            Self::AppendBeforeRetainedBaseline { .. } => "APPEND_BEFORE_RETAINED_BASELINE",
            Self::WriteLockPoisoned => "WRITE_LOCK_POISONED",
            Self::QueueCapacity => "QUEUE_CAPACITY_ZERO",
            Self::QueueFull => "JOURNAL_QUEUE_FULL",
            Self::QueueShutdown => "QUEUE_SHUTDOWN",
            Self::WrongRun { .. } => "WRONG_RUN",
            Self::SequenceGap { .. } => "JOURNAL_SEQUENCE_GAP",
            Self::ReplayKeyMismatch { .. } => "REPLAY_KEY_PAYLOAD_MISMATCH",
            Self::ReplayEnvelopeSequenceMismatch { .. } => "REPLAY_ENVELOPE_SEQUENCE_MISMATCH",
            Self::SequenceOverflow => "SEQUENCE_OVERFLOW",
            Self::BadMagic { .. } => "BAD_MAGIC",
            Self::UnsupportedSchemaVersion { .. } => "UNSUPPORTED_SCHEMA_VERSION",
            Self::MigrationRequired { .. } => "MIGRATION_REQUIRED",
            Self::UnknownRecordKind { .. } => "UNKNOWN_RECORD_KIND",
            Self::RecordKindFamilyMismatch { .. } => "RECORD_KIND_FAMILY_MISMATCH",
            Self::RecordKindPayloadMismatch { .. } => "INVALID_JOURNAL_EVENT",
            Self::HeaderLengthMismatch { .. } => "HEADER_LENGTH_MISMATCH",
            Self::PayloadTooLarge { .. } => "PAYLOAD_TOO_LARGE",
            Self::HeaderChecksumMismatch => "HEADER_CHECKSUM_MISMATCH",
            Self::PayloadDigestMismatch => "PAYLOAD_DIGEST_MISMATCH",
            Self::UnexpectedEof => "UNEXPECTED_EOF",
            Self::PostcardDecodeFailed(_) => "POSTCARD_DECODE_FAILED",
            Self::PostcardEncodeFailed(_) => "ARTIFACT_POSTCARD_ENCODE_FAILED",
            Self::InvalidEvent => "INVALID_JOURNAL_EVENT",
            Self::ArtifactMalformed | Self::OwnedInputs(_) => "ARTIFACT_MALFORMED",
            Self::ArtifactValidation(_) | Self::ArtifactActionRegistry(_) => "ARTIFACT_MALFORMED",
            Self::WorkflowReconstruction(_) => "ARTIFACT_MALFORMED",
            Self::CompiledIrReadback(_) => "ARTIFACT_MALFORMED",
            Self::AdmissionAllocationFailed(_) => "ARTIFACT_MALFORMED",
            Self::ArtifactChecksumMismatch => "ARTIFACT_CHECKSUM_MISMATCH",
            Self::InvalidGateCount { .. } => "INVALID_GATE_COUNT",
            Self::MissingRequiredProofFlag { .. } => "MISSING_REQUIRED_PROOF_FLAG",
            Self::ArtifactNotFound { .. } => "ARTIFACT_NOT_FOUND",
            Self::AdmissionRequired
            | Self::ArtifactInvalid { .. }
            | Self::InputTooLarge { .. }
            | Self::InputSchemaMismatch
            | Self::CapabilityDenied
            | Self::SecretUnavailable
            | Self::RunAlreadyExists
            | Self::ActiveRunCapacityExceeded
            | Self::FrameAllocationFailed
            | Self::AdmissionJournalFailed
            | Self::StrictDurabilityFailed
            | Self::ArtifactVersionIncompatible { .. }
            | Self::ClockUnavailable => "ARTIFACT_MALFORMED",
            Self::TooManyEvents { .. } => "TOO_MANY_EVENTS",
            Self::ReplayAllocationFailed { .. } => "REPLAY_ALLOCATION_FAILED",
            Self::ProcessLockHeld { .. } => "PROCESS_LOCK_HELD",
            Self::ProcessLockIo { .. } => "PROCESS_LOCK_IO",
            Self::InvalidConfig { .. } => "INVALID_CONFIG",
            Self::UnsupportedReadOnly => "UNSUPPORTED_READ_ONLY",
            Self::InvalidRunId { .. } => "INVALID_RUN_ID",
            Self::JournalBatchBytesExceeded { .. } => "JOURNAL_BATCH_BYTES_EXCEEDED",
            Self::MalformedKeyspaceRow { .. } => "MALFORMED_KEYSPACE_ROW",
            Self::BatchAborted => "BATCH_ABORTED",
            Self::IndexStatusStateCollision { .. } => "INDEX_STATUS_STATE_COLLISION",
            Self::IndexRecordKeyMismatch { .. } => "INDEX_RECORD_KEY_MISMATCH",
            Self::EmergencyDenyMarkerUnsupportedVersion { .. } => {
                "EMERGENCY_DENY_UNSUPPORTED_VERSION"
            }
            Self::EmergencyDenyMarkerMalformed => "EMERGENCY_DENY_MALFORMED",
            Self::Trim(_) => "FJALL_ERROR_DELEGATED",
        };
        SymbolicCode::from_static(s).unwrap_or(SymbolicCode::INTERNAL_INVARIANT)
    }
}

impl HasSymbolicCode for JournalError {
    fn symbolic_code(&self) -> SymbolicCode {
        self.diagnostic_code()
            .symbolic_code()
            .unwrap_or(SymbolicCode::INTERNAL_INVARIANT)
    }
}
