//! Every storage error is placed, and a device error is never taken for a bad record.
use super::{JournalError as E, JournalFault};
use crate::{TrimError, types::EventSeq};
use vb_core::{RunId, WorkflowDigest};

const RUN: RunId = RunId::new(7);
const SEQ: EventSeq = EventSeq::ZERO;
const DIGEST: WorkflowDigest = WorkflowDigest::from_bytes([7; 32]);

fn device() -> E {
    E::Fjall(fjall::Error::Io(std::io::Error::other("device")))
}

fn io() -> std::io::Error {
    std::io::Error::other("lock file")
}

fn path() -> Box<std::path::Path> {
    std::path::PathBuf::from("db").into_boxed_path()
}

fn store_faults() -> Vec<E> {
    vec![
        device(),
        E::CompiledIrReadback(Box::new(device())),
        E::Trim(Box::new(TrimError::Fjall(fjall::Error::Io(io())))),
        E::Trim(Box::new(TrimError::Journal(device()))),
        E::Trim(Box::new(TrimError::Journal(E::CompiledIrReadback(
            Box::new(E::UnexpectedEof),
        )))),
        E::WriteLockPoisoned,
        E::QueueCapacity,
        E::QueueShutdown,
        E::BatchAborted,
        E::AdmissionJournalFailed,
        E::StrictDurabilityFailed,
        E::ClockUnavailable,
        E::InvalidConfig {
            field: "f",
            reason: "r",
        },
        E::UnsupportedReadOnly,
        E::ProcessLockHeld {
            path: path(),
            source: rustix::io::Errno::AGAIN,
            holder_pid: None,
        },
        E::ProcessLockIo {
            path: path(),
            source: io(),
        },
        E::EmergencyDenyMarkerUnsupportedVersion { version: 9 },
        E::EmergencyDenyMarkerMalformed,
    ]
}

fn codec_faults() -> Vec<E> {
    vec![
        E::Encode(postcard::Error::SerializeBufferFull),
        E::PostcardEncodeFailed(postcard::Error::SerializeBufferFull),
        E::PostcardDecodeFailed(postcard::Error::DeserializeUnexpectedEnd),
        E::KeyCapacity,
        E::BadMagic { found: 1 },
        E::UnsupportedSchemaVersion { version: 9 },
        E::MigrationRequired { from: 1, to: 2 },
        E::UnknownRecordKind { kind: 999 },
        E::RecordKindFamilyMismatch { magic: 1, kind: 2 },
        E::RecordKindPayloadMismatch {
            envelope_kind: 1,
            payload_kind: 2,
        },
        E::HeaderLengthMismatch { found: 1 },
        E::PayloadTooLarge { len: 2, max: 1 },
        E::HeaderChecksumMismatch,
        E::PayloadDigestMismatch,
        E::UnexpectedEof,
        E::MalformedKeyspaceRow {
            prefix: 1,
            expected_len: 2,
            actual_len: 3,
        },
        E::InvalidEvent,
        E::IndexStatusStateCollision { byte: 1, min: 2 },
        E::IndexRecordKeyMismatch {
            keyspace: "k",
            field: "f",
        },
    ]
}

fn run_faults() -> Vec<E> {
    vec![
        E::DuplicateEvent { run: RUN, seq: SEQ },
        E::DuplicateStagedKey { run: RUN, seq: SEQ },
        E::AppendBeforeRetainedBaseline {
            run: RUN,
            seq: SEQ,
            baseline: SEQ,
        },
        E::QueueFull,
        E::JournalBatchBytesExceeded {
            attempted: 2,
            limit: 1,
        },
        E::WrongRun {
            expected: RUN,
            actual: RunId::new(8),
        },
        E::SequenceGap {
            expected: SEQ,
            actual: EventSeq::new(2),
        },
        E::ReplayKeyMismatch {
            run: RUN,
            key_seq: 1,
            payload_seq: 2,
        },
        E::ReplayEnvelopeSequenceMismatch {
            run: RUN,
            envelope_seq: 1,
            payload_seq: 2,
        },
        E::SequenceOverflow,
        E::InputTooLarge { len: 2, max: 1 },
        E::InputSchemaMismatch,
        E::OwnedInputs(crate::OwnedInputError::IdentityMismatch),
        E::CapabilityDenied,
        E::SecretUnavailable,
        E::RunAlreadyExists,
        E::InvalidRunId { run: RUN },
        E::ActiveRunCapacityExceeded,
        E::FrameAllocationFailed,
        E::TooManyEvents {
            run: RUN,
            limit: 1,
            observed: 2,
        },
        E::ReplayAllocationFailed {
            run: RUN,
            requested: 1,
        },
        E::Trim(Box::new(TrimError::NoDurableSnapshot { run: RUN })),
    ]
}

fn artifact_faults() -> Result<Vec<E>, Box<dyn std::error::Error>> {
    let mut oversized: Vec<u64> = Vec::new();
    let allocation = oversized
        .try_reserve(usize::MAX)
        .err()
        .ok_or("an impossible reservation must fail")?;
    let version = crate::compat::SchemaVersion::new(1, 0, 0);
    Ok(vec![
        E::ArtifactMalformed,
        E::ArtifactValidation(vb_validate::ValidationError::DuplicateKey),
        E::ArtifactActionRegistry(vb_core::action::ActionRegistryError::IndexOverflow { index: 1 }),
        E::WorkflowReconstruction(vb_core::WorkflowError::ConcurrentProfileRequired {
            step: vb_core::StepIdx::ZERO,
        }),
        E::CompiledIrReadback(Box::new(E::PayloadDigestMismatch)),
        E::AdmissionAllocationFailed(allocation),
        E::ArtifactChecksumMismatch,
        E::InvalidGateCount { found: 1 },
        E::MissingRequiredProofFlag { flag: "f" },
        E::ArtifactNotFound { digest: DIGEST },
        E::AdmissionRequired,
        E::ArtifactInvalid {
            source: crate::error::ArtifactInvalidSource::PayloadDigestMismatch,
        },
        E::ArtifactVersionIncompatible {
            held: version,
            required: version,
            class: crate::compat::CompatibilityClass::Rejected,
        },
    ])
}

#[test]
fn every_storage_error_is_a_bad_record_or_a_bad_store() -> Result<(), Box<dyn std::error::Error>> {
    let mut seen = std::collections::HashSet::new();
    let mut records = codec_faults();
    records.extend(run_faults());
    records.extend(artifact_faults()?);
    for (errors, expected) in [
        (store_faults(), JournalFault::Store),
        (records, JournalFault::Record),
    ] {
        for error in errors {
            check_assert_eq!(error.fault(), expected, "{error:?}");
            seen.insert(std::mem::discriminant(&error));
        }
    }
    check_assert_eq!(seen.len(), 68);
    Ok(())
}
