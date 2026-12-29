//! Every runtime error is placed, so a new one cannot stop startup unnoticed.
use super::{RecoveryFault as F, RuntimeError as E};
use std::sync::Arc;
use vb_core::ids::{ActionId, RunId, WorkflowDigest};
use vb_core::manual_gate::{ApproverId, GateId};
use vb_storage::JournalError;

const RUN: RunId = RunId::new(7);
const DIGEST: WorkflowDigest = WorkflowDigest::from_bytes([7; 32]);
const ACTION: ActionId = ActionId::new(1);
const GATE: GateId = GateId::new(1);
const VARIANTS: usize = 72;

fn stored(error: JournalError) -> E {
    E::StorageJournalAppend {
        source: Arc::new(error),
    }
}

fn header(error: JournalError) -> E {
    E::AdmissionHeaderPersistenceFailed {
        source: Arc::new(error),
    }
}

fn rollback(primary: E, rollback: E) -> E {
    E::RollbackFailed {
        operation: "op",
        primary: Box::new(primary),
        rollback: Box::new(rollback),
    }
}

fn engine_faults() -> Vec<E> {
    vec![
        stored(JournalError::StrictDurabilityFailed),
        stored(JournalError::WriteLockPoisoned),
        header(JournalError::StrictDurabilityFailed),
        rollback(E::RunNotFound, E::JournalPoisoned),
        rollback(stored(JournalError::StrictDurabilityFailed), E::RunNotFound),
        rollback(E::RunNotFound, rollback(E::RunNotFound, E::RunNotFound)),
        E::ShardAllocationFailed { requested: 1 },
        E::TraceCapacityOverflow { requested: 1 },
        E::ShutdownInProgress,
        E::JournalPoisoned,
        E::JournalFull { capacity: 1 },
        E::UnsupportedAsyncStrictAck,
        E::CommandQueueCapacityExceeded {
            capacity: 2,
            max: 1,
        },
        E::ActiveRunCapacityZero,
        E::OpenGateCapacityZero,
        E::ShardNotFound { shard: 1 },
        E::UnsupportedDurabilityProfile {
            profile_debug: String::from("p"),
        },
        E::IntrospectionEpochExhausted,
        E::RecoveryNotAvailable,
    ]
}

fn capacity_faults() -> Vec<E> {
    vec![
        E::QueueFull,
        E::ActiveRunCapacityExceeded { capacity: 1 },
        E::FramePoolUnavailable,
        E::ResourceQuotaExceeded {
            resource: "r",
            requested: 2,
            available: 1,
        },
        E::OpenGateCapacityExceeded { capacity: 1 },
    ]
}

fn state_faults() -> Vec<E> {
    vec![
        stored(JournalError::UnexpectedEof),
        stored(JournalError::QueueFull),
        header(JournalError::QueueFull),
        rollback(E::RunNotFound, E::RunNotFound),
        E::SecretUnavailable,
        E::PerRunQueueDepthExceeded {
            run: RUN,
            pending: 2,
            limit: 1,
        },
        E::RunNotFound,
        E::NotResumable {
            run: RUN,
            current_state: crate::shard::RuntimeState::Running,
        },
        E::RunAlreadyExists,
        E::UnsupportedOperation { operation: "o" },
        E::Core {
            source: Box::new(vb_core::errors::CoreError::InvalidProgramCounter {
                step: vb_core::StepIdx::ZERO,
            }),
        },
        E::EngineDriveFailed {
            run: RUN,
            source: Box::new(vb_core::errors::CoreError::InvalidProgramCounter {
                step: vb_core::StepIdx::ZERO,
            }),
        },
        E::StaleAttempt {
            incoming: 1,
            current: 2,
        },
        E::StaleFencingToken { incoming: 1 },
        E::AttemptBeyondMax { attempt: 2, max: 1 },
        E::RetryBlockedOnUndrainedJournal { run: RUN },
        E::InvalidTimerFire,
        E::UnsupportedFullRecoveryHydration,
        E::InvalidRecoveryHydration,
        E::ResourceAccountingUnderflow { resource: "r" },
        E::EncodeFailed,
        E::UnsupportedRuntimeJournalEventMapping { event_kind: "e" },
        E::RuntimeJournalTimestampOutOfRange {
            event_kind: "e",
            timestamp: 1,
        },
        E::MigrateSelf,
        E::RecoveryCannotResume {
            reason: String::from("r"),
        },
        E::Recovery {
            error: String::from("e"),
        },
    ]
}

fn gate_faults() -> Result<Vec<E>, Box<dyn std::error::Error>> {
    let person = |name: &str| ApproverId::new(name.to_owned()).ok_or("approver");
    Ok(vec![
        E::InvalidGateDecisionRecord,
        E::InvalidGateOpenedRecord,
        E::GateAlreadyOpen { gate: GATE },
        E::GateNotOpen { gate: GATE },
        E::GateEvaluationFailed {
            source: crate::manual_gate::GateError::EvidenceDigestMismatch,
        },
        E::GateRunNotSuspendable {
            run: RUN,
            state: crate::shard::RuntimeState::Running,
        },
        E::GateJournalBudgetExceeded { gate: GATE },
        E::GateWrongDelegate {
            gate: GATE,
            expected: person("a")?,
            actual: person("b")?,
        },
        E::GateRunMismatch {
            gate: GATE,
            expected: RUN,
            actual: RunId::new(8),
        },
        E::GateOpenBlocksResume {
            run: RUN,
            gate: GATE,
        },
    ])
}

fn admission_faults() -> Vec<E> {
    vec![
        E::AdmissionArtifactNotFound { digest: DIGEST },
        E::AdmissionArtifactInvalid { digest: DIGEST },
        E::AdmissionArtifactDigestMismatch {
            requested: DIGEST,
            found: DIGEST,
        },
        E::AdmissionCapabilityDenied {
            action: ACTION,
            required: vb_core::capability::Capability::new("c".into(), ACTION),
            granted: vb_core::CapabilitySet::empty(),
        },
        E::AdmissionCapabilityCountMismatch {
            required_count: 1,
            granted_count: 0,
        },
        E::AdmissionActionRegistryMismatch {
            digest: DIGEST,
            expected_count: 1,
            submitted_count: 0,
        },
        E::AdmissionActionAbiDigestMismatch {
            action: ACTION,
            expected: DIGEST,
            submitted: DIGEST,
        },
        E::AdmissionArtifactStale { digest: DIGEST },
        E::CompatGateBlocked {
            run: RUN,
            source: vb_storage::compat::CompatError::Rejected {
                boundary: vb_storage::compat::CompatBoundary::IrVersion,
            },
        },
        E::AdmissionDigestMismatch {
            requested: DIGEST,
            record: DIGEST,
            envelope: DIGEST,
        },
    ]
}

fn value_faults() -> Vec<E> {
    vec![
        E::InvalidActionCompletion,
        E::ActionOutputLengthMismatch {
            declared: 1,
            actual: 2,
        },
        E::ActionOutputTooLarge { size: 2, max: 1 },
        E::ActionOutputBlobTooLarge { size: 2, max: 1 },
        E::ActionTaintDowngrade {
            required: vb_core::Taint::Secret,
            supplied: vb_core::Taint::Clean,
        },
        E::SecretResultNotAllowed,
        E::IpcPayloadSizeExceeded { size: 2, max: 1 },
        E::RuntimeInputSlotKindMismatch {
            slot: vb_core::SlotIdx::ZERO,
            expected: vb_core::InputSlotKind::I64,
            actual: vb_core::InputSlotKind::Bool,
        },
        E::ContractValidationError {
            action: ACTION,
            error: String::from("e"),
        },
    ]
}

#[test]
fn every_runtime_error_concerns_one_run_the_room_or_the_engine()
-> Result<(), Box<dyn std::error::Error>> {
    let mut one_run = state_faults();
    one_run.extend(gate_faults()?);
    one_run.extend(admission_faults());
    one_run.extend(value_faults());
    let mut seen = std::collections::HashSet::new();
    for (errors, expected) in [
        (engine_faults(), F::Engine),
        (capacity_faults(), F::Capacity),
        (one_run, F::Run),
    ] {
        for error in errors {
            check_assert_eq!(error.recovery_fault(), expected, "{error:?}");
            seen.insert(std::mem::discriminant(&error));
        }
    }
    check_assert_eq!(seen.len(), VARIANTS);
    Ok(())
}

/// A failing device is not a harmless refusal; a record that does not decode is.
#[test]
fn a_recovery_read_keeps_the_fault_of_the_store() {
    let device = E::from_recovery_read(JournalError::StrictDurabilityFailed);
    let record = E::from_recovery_read(JournalError::HeaderChecksumMismatch);
    assert_eq!(device.recovery_fault(), F::Engine);
    assert_eq!(
        record,
        E::Recovery {
            error: JournalError::HeaderChecksumMismatch.to_string()
        }
    );
    assert_eq!(record.recovery_fault(), F::Run);
}
