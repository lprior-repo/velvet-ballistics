use super::JournalError;
use crate::TrimError;

// Exhaustively list fields so adding a variant or payload requires an equality decision.
macro_rules! structural_eq {
    ($ty:ident, units [$($unit:ident),*], values [$($value:ident),*],
     records [$($record:ident { $($field:ident),+ }),*],
     sources [$($source:ident => $compare:ident),*] $(, io $io:ident)? $(,)?) => {
        impl PartialEq for $ty {
            fn eq(&self, other: &Self) -> bool {
                match self {
                    $(Self::$io { path, source } => matches!(other, Self::$io { path: p, source: s } if path == p && io_key(source) == io_key(s)),)?
                    $(Self::$unit => matches!(other, Self::$unit),)*
                    $(Self::$value(a) => matches!(other, Self::$value(b) if a == b),)*
                    $(Self::$record { $($field),+ } => {
                        let left = ($($field,)+);
                        matches!(other, Self::$record { $($field),+ } if left == ($($field,)+))
                    },)*
                    $(Self::$source(a) => matches!(other, Self::$source(b) if $compare(a, b)),)*
                }
            }
        }
        impl Eq for $ty {}
    };
}

structural_eq!(TrimError,
    units [], values [Journal],
    records [NoDurableSnapshot { run }, RetentionPolicyBlocks { run },
        DestructiveTrimDisabled { run, cutoff_seq }, IncompleteTrim { deleted_count }],
    sources [Fjall => same_fjall],
);

// Compare OS errors by stable category and raw code, not localized messages or
// arbitrary user-defined error formatting. Opaque storage failures use their tag.
fn io_key(error: &std::io::Error) -> (std::io::ErrorKind, Option<i32>) {
    (error.kind(), error.raw_os_error())
}

fn same_fjall(left: &fjall::Error, right: &fjall::Error) -> bool {
    use fjall::Error as E;
    match (left, right) {
        (E::Io(a), E::Io(b)) => io_key(a) == io_key(b),
        (E::Storage(a), E::Storage(b)) => std::mem::discriminant(a) == std::mem::discriminant(b),
        (E::JournalRecovery(a), E::JournalRecovery(b)) => a == b,
        (E::InvalidVersion(a), E::InvalidVersion(b)) => a == b,
        (E::Decompress(a), E::Decompress(b)) => a == b,
        (E::InvalidTag(a), E::InvalidTag(b)) => a == b,
        _ => std::mem::discriminant(left) == std::mem::discriminant(right),
    }
}

structural_eq!(JournalError,
    units [
        KeyCapacity, WriteLockPoisoned, QueueCapacity, QueueFull, BatchAborted, QueueShutdown,
        SequenceOverflow, HeaderChecksumMismatch, PayloadDigestMismatch, UnexpectedEof,
        InvalidEvent, ArtifactMalformed, ArtifactChecksumMismatch, AdmissionRequired,
        InputSchemaMismatch, CapabilityDenied, SecretUnavailable, RunAlreadyExists,
        ActiveRunCapacityExceeded, FrameAllocationFailed, AdmissionJournalFailed,
        StrictDurabilityFailed, ClockUnavailable, UnsupportedReadOnly, EmergencyDenyMarkerMalformed
    ],
    values [
        Encode, PostcardEncodeFailed, PostcardDecodeFailed, ArtifactValidation,
        ArtifactActionRegistry, WorkflowReconstruction, CompiledIrReadback,
        AdmissionAllocationFailed, OwnedInputs, Trim
    ],
    records [
        DuplicateEvent { run, seq }, DuplicateStagedKey { run, seq },
        AppendBeforeRetainedBaseline { run, seq, baseline },
        JournalBatchBytesExceeded { attempted, limit }, WrongRun { expected, actual },
        SequenceGap { expected, actual }, ReplayKeyMismatch { run, key_seq, payload_seq },
        ReplayEnvelopeSequenceMismatch { run, envelope_seq, payload_seq },
        BadMagic { found }, UnsupportedSchemaVersion { version }, MigrationRequired { from, to },
        UnknownRecordKind { kind }, RecordKindFamilyMismatch { magic, kind },
        RecordKindPayloadMismatch { envelope_kind, payload_kind }, HeaderLengthMismatch { found },
        PayloadTooLarge { len, max }, MalformedKeyspaceRow { prefix, expected_len, actual_len },
        InvalidGateCount { found }, MissingRequiredProofFlag { flag }, ArtifactNotFound { digest },
        ArtifactInvalid { source }, InputTooLarge { len, max }, InvalidRunId { run },
        IndexStatusStateCollision { byte, min }, IndexRecordKeyMismatch { keyspace, field },
        TooManyEvents { run, limit, observed }, ReplayAllocationFailed { run, requested },
        InvalidConfig { field, reason }, ProcessLockHeld { path, source, holder_pid },
        EmergencyDenyMarkerUnsupportedVersion { version },
        ArtifactVersionIncompatible { held, required, class }
    ],
    sources [Fjall => same_fjall], io ProcessLockIo,
);
