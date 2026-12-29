use super::RuntimeError;
use std::error::Error;
use std::str::FromStr;
use std::sync::Arc;
use vb_core::DiagnosticCode;

mod core_mapping;
#[cfg(test)]
mod proptest_vb_edvbj_diagnostic_code;

#[test]
fn wrapped_core_errors_keep_their_own_codes() {
    let error = RuntimeError::from(vb_core::errors::CoreError::DivisionByZero);
    assert_eq!(
        error.diagnostic_code(),
        vb_core::errors::CoreError::DIVISION_BY_ZERO_CODE
    );
    assert_eq!(error.runtime_code(), None);

    let error = RuntimeError::from(vb_core::errors::CoreError::QueueFull);
    assert_eq!(
        error.diagnostic_code(),
        vb_core::errors::CoreError::QUEUE_FULL_CODE
    );
    assert_eq!(error.runtime_code(), Some("QUEUE_FULL"));
}

#[test]
fn recovery_errors_are_not_reported_as_storage_failures() {
    let error = RuntimeError::Recovery {
        error: "replay rejected".into(),
    };
    assert_eq!(
        error.diagnostic_code(),
        vb_core::errors::CoreError::INTERNAL_INVARIANT_CODE
    );
    assert_eq!(error.runtime_code(), None);
}
#[test]
fn admission_durability_error_variants_are_exhaustive() {
    let admission_error = RuntimeError::AdmissionHeaderPersistenceFailed {
        source: Arc::new(vb_storage::JournalError::QueueFull),
    };

    assert_eq!(
        admission_error.diagnostic_code(),
        RuntimeError::ADMISSION_HEADER_PERSISTENCE_FAILED_CODE
    );
    assert_eq!(
        admission_error.source().map(ToString::to_string),
        Some(String::from("journal writer queue is full"))
    );
    assert_eq!(
        RuntimeError::RunAlreadyExists.diagnostic_code(),
        DiagnosticCode::new(0x2004)
    );
}

#[test]
fn admission_durability_errors_have_stable_codes() {
    let admission_error = RuntimeError::AdmissionHeaderPersistenceFailed {
        source: Arc::new(vb_storage::JournalError::QueueFull),
    };

    assert_eq!(
        admission_error.diagnostic_code(),
        RuntimeError::ADMISSION_HEADER_PERSISTENCE_FAILED_CODE
    );
    assert_eq!(
        admission_error.runtime_code(),
        Some("ADMISSION_DURABILITY_ERROR")
    );
}

#[test]
fn duplicate_run_id_preserves_stable_diagnostic_code() {
    let duplicate = RuntimeError::RunAlreadyExists;
    let admission_error = RuntimeError::AdmissionHeaderPersistenceFailed {
        source: Arc::new(vb_storage::JournalError::QueueFull),
    };

    assert_eq!(duplicate.diagnostic_code(), DiagnosticCode::new(0x2004));
    assert_ne!(
        duplicate.diagnostic_code(),
        admission_error.diagnostic_code()
    );
    assert_eq!(duplicate.runtime_code(), None);
}

#[test]
fn runtime_error_runtime_code_is_absent_without_section_17_equivalent() {
    assert_eq!(RuntimeError::RunNotFound.runtime_code(), None);
    assert_eq!(RuntimeError::FramePoolUnavailable.runtime_code(), None);
}

#[test]
fn runtime_input_slot_kind_mismatch_preserves_stable_diagnostic_code() {
    let error = RuntimeError::RuntimeInputSlotKindMismatch {
        slot: vb_core::SlotIdx::new(0),
        expected: vb_core::InputSlotKind::Null,
        actual: vb_core::InputSlotKind::Bool,
    };

    assert_eq!(
        error.diagnostic_code(),
        RuntimeError::UNSUPPORTED_OPERATION_CODE
    );
    assert_eq!(error.diagnostic_code(), DiagnosticCode::new(0x2005));
    assert_eq!(error.runtime_code(), None);
}

#[test]
fn ownership_refusals_are_not_service_failures() {
    assert!(RuntimeError::InvalidActionCompletion.is_action_ownership_refusal());
    assert!(
        RuntimeError::GateOpenBlocksResume {
            run: vb_core::RunId::new(1),
            gate: vb_core::manual_gate::GateId::new(1),
        }
        .is_action_ownership_refusal()
    );
    assert!(!RuntimeError::JournalPoisoned.is_action_ownership_refusal());
    assert!(
        !RuntimeError::StorageJournalAppend {
            source: std::sync::Arc::new(vb_storage::JournalError::WriteLockPoisoned),
        }
        .is_action_ownership_refusal()
    );
}

#[test]
fn open_gate_capacity_errors_have_stable_codes() {
    assert_eq!(
        RuntimeError::OpenGateCapacityExceeded { capacity: 2 }.diagnostic_code(),
        DiagnosticCode::new(0x2027)
    );
    assert_eq!(
        RuntimeError::OpenGateCapacityExceeded { capacity: 2 }.runtime_code(),
        Some("QUEUE_FULL")
    );
    assert_eq!(
        RuntimeError::OpenGateCapacityZero.diagnostic_code(),
        DiagnosticCode::new(0x2028)
    );
    assert_eq!(RuntimeError::OpenGateCapacityZero.runtime_code(), None);
}

#[test]
fn runtime_error_diagnostic_codes_are_unique() {
    let codes = [
        RuntimeError::QueueFull.diagnostic_code(),
        RuntimeError::RunNotFound.diagnostic_code(),
        RuntimeError::ActiveRunCapacityExceeded { capacity: 1 }.diagnostic_code(),
        RuntimeError::RunAlreadyExists.diagnostic_code(),
        RuntimeError::UnsupportedOperation { operation: "x" }.diagnostic_code(),
        RuntimeError::ShutdownInProgress.diagnostic_code(),
        RuntimeError::JournalPoisoned.diagnostic_code(),
        RuntimeError::from(vb_storage::JournalError::QueueFull).diagnostic_code(),
        RuntimeError::UnsupportedAsyncStrictAck.diagnostic_code(),
        RuntimeError::FramePoolUnavailable.diagnostic_code(),
        RuntimeError::InvalidActionCompletion.diagnostic_code(),
        RuntimeError::StaleAttempt {
            incoming: 1,
            current: 2,
        }
        .diagnostic_code(),
        RuntimeError::AttemptBeyondMax { attempt: 4, max: 3 }.diagnostic_code(),
        RuntimeError::InvalidTimerFire.diagnostic_code(),
        RuntimeError::UnsupportedFullRecoveryHydration.diagnostic_code(),
        RuntimeError::InvalidRecoveryHydration.diagnostic_code(),
    ];
    assert_eq!(codes.len(), 16);
    let seen = std::collections::BTreeSet::from(codes);
    assert_eq!(seen.len(), 14);
}

#[test]
fn previously_unregistered_runtime_codes_map_to_specific_symbolic_codes() {
    assert_eq!(
        RuntimeError::PerRunQueueDepthExceeded {
            run: vb_core::ids::RunId::new(1),
            pending: 3,
            limit: 2,
        }
        .symbolic_code()
        .as_str(),
        "PER_RUN_QUEUE_DEPTH_EXCEEDED"
    );
    assert_eq!(
        RuntimeError::PerRunQueueDepthExceeded {
            run: vb_core::ids::RunId::new(1),
            pending: 3,
            limit: 2,
        }
        .diagnostic_code(),
        DiagnosticCode::new(0x2024)
    );
    assert_eq!(
        RuntimeError::AdmissionActionRegistryMismatch {
            digest: vb_core::ids::WorkflowDigest::from_bytes([0xEE; 32]),
            expected_count: 3,
            submitted_count: 2,
        }
        .symbolic_code()
        .as_str(),
        "ADMISSION_ACTION_REGISTRY_MISMATCH"
    );
    assert_eq!(
        RuntimeError::AdmissionActionRegistryMismatch {
            digest: vb_core::ids::WorkflowDigest::from_bytes([0xEE; 32]),
            expected_count: 3,
            submitted_count: 2,
        }
        .diagnostic_code(),
        DiagnosticCode::new(0x2021)
    );
    assert_eq!(
        RuntimeError::AdmissionActionAbiDigestMismatch {
            action: vb_core::ids::ActionId::new(1),
            expected: vb_core::ids::WorkflowDigest::from_bytes([0xAA; 32]),
            submitted: vb_core::ids::WorkflowDigest::from_bytes([0xBB; 32]),
        }
        .symbolic_code()
        .as_str(),
        "ADMISSION_ACTION_ABI_DIGEST_MISMATCH"
    );
    assert_eq!(
        RuntimeError::AdmissionActionAbiDigestMismatch {
            action: vb_core::ids::ActionId::new(1),
            expected: vb_core::ids::WorkflowDigest::from_bytes([0xAA; 32]),
            submitted: vb_core::ids::WorkflowDigest::from_bytes([0xBB; 32]),
        }
        .diagnostic_code(),
        DiagnosticCode::new(0x2022)
    );
    assert_eq!(
        RuntimeError::RetryBlockedOnUndrainedJournal {
            run: vb_core::ids::RunId::new(7),
        }
        .symbolic_code()
        .as_str(),
        "RETRY_BLOCKED_ON_UNDRAINED_JOURNAL"
    );
    assert_eq!(
        RuntimeError::RetryBlockedOnUndrainedJournal {
            run: vb_core::ids::RunId::new(7),
        }
        .diagnostic_code(),
        DiagnosticCode::new(0x2023)
    );
    assert_eq!(
        RuntimeError::CompatGateBlocked {
            run: vb_core::ids::RunId::new(1),
            source: vb_storage::compat::CompatError::ReplayOnlyLiveEffect {
                boundary: vb_storage::compat::CompatBoundary::IrVersion,
            },
        }
        .symbolic_code()
        .as_str(),
        "COMPAT_GATE_BLOCKED"
    );
    assert_eq!(
        RuntimeError::CompatGateBlocked {
            run: vb_core::ids::RunId::new(1),
            source: vb_storage::compat::CompatError::ReplayOnlyLiveEffect {
                boundary: vb_storage::compat::CompatBoundary::IrVersion,
            },
        }
        .diagnostic_code(),
        DiagnosticCode::new(0x2025)
    );
    assert_eq!(
        RuntimeError::OpenGateCapacityExceeded { capacity: 2 }
            .symbolic_code()
            .as_str(),
        "OPEN_GATE_CAPACITY_EXCEEDED"
    );
    assert_eq!(
        RuntimeError::OpenGateCapacityZero.symbolic_code().as_str(),
        "OPEN_GATE_CAPACITY_ZERO"
    );
    let rollback = RuntimeError::RollbackFailed {
        operation: "test",
        primary: Box::new(RuntimeError::RunNotFound),
        rollback: Box::new(RuntimeError::RunNotFound),
    };
    assert_eq!(rollback.diagnostic_code(), DiagnosticCode::new(0x2020));
    assert_eq!(
        DiagnosticCode::new(0x2020)
            .symbolic_code()
            .map(vb_core::SymbolicCode::as_str),
        Some("ROLLBACK_FAILED")
    );
    assert_eq!(rollback.symbolic_code().as_str(), "RUN_NOT_FOUND");
}

#[test]
fn runtime_error_diagnostic_code_catalog() {
    assert_eq!(
        RuntimeError::QueueFull.diagnostic_code(),
        DiagnosticCode::new(0x2001)
    );
    assert_eq!(
        RuntimeError::RunNotFound.diagnostic_code(),
        DiagnosticCode::new(0x2002)
    );
    assert_eq!(
        RuntimeError::ActiveRunCapacityExceeded { capacity: 8 }.diagnostic_code(),
        DiagnosticCode::new(0x2003)
    );
    assert_eq!(
        RuntimeError::RunAlreadyExists.diagnostic_code(),
        DiagnosticCode::new(0x2004)
    );
    assert_eq!(
        RuntimeError::UnsupportedOperation { operation: "op" }.diagnostic_code(),
        DiagnosticCode::new(0x2005)
    );
    assert_eq!(
        RuntimeError::ShutdownInProgress.diagnostic_code(),
        DiagnosticCode::new(0x2006)
    );
    assert_eq!(
        RuntimeError::JournalPoisoned.diagnostic_code(),
        DiagnosticCode::new(0x2007)
    );
    assert_eq!(
        RuntimeError::from(vb_storage::JournalError::QueueFull).diagnostic_code(),
        DiagnosticCode::new(0x2008)
    );
    assert_eq!(
        RuntimeError::UnsupportedAsyncStrictAck.diagnostic_code(),
        DiagnosticCode::new(0x2009)
    );
    assert_eq!(
        RuntimeError::FramePoolUnavailable.diagnostic_code(),
        DiagnosticCode::new(0x200A)
    );
    assert_eq!(
        RuntimeError::InvalidActionCompletion.diagnostic_code(),
        DiagnosticCode::new(0x200B)
    );
    assert_eq!(
        RuntimeError::InvalidTimerFire.diagnostic_code(),
        DiagnosticCode::new(0x200C)
    );
    assert_eq!(
        RuntimeError::UnsupportedFullRecoveryHydration.diagnostic_code(),
        DiagnosticCode::new(0x200D)
    );
    assert_eq!(
        RuntimeError::InvalidRecoveryHydration.diagnostic_code(),
        DiagnosticCode::new(0x200E)
    );
}

#[test]
fn post_wave15_runtime_diagnostic_codes_are_unique_and_pinned() {
    let codes = [
        RuntimeError::ADMISSION_CAPABILITY_COUNT_MISMATCH_CODE,
        RuntimeError::ROLLBACK_FAILED_CODE,
        RuntimeError::ADMISSION_ACTION_REGISTRY_MISMATCH_CODE,
        RuntimeError::ADMISSION_ACTION_ABI_DIGEST_MISMATCH_CODE,
        RuntimeError::RETRY_BLOCKED_ON_UNDRAINED_JOURNAL_CODE,
        RuntimeError::PER_RUN_QUEUE_DEPTH_EXCEEDED_CODE,
        RuntimeError::COMPAT_GATE_BLOCKED_CODE,
        RuntimeError::SECRET_UNAVAILABLE_CODE,
        RuntimeError::INTROSPECTION_EPOCH_EXHAUSTED_CODE,
    ];
    let expected: [u16; 9] = [
        0x201F, 0x2020, 0x2021, 0x2022, 0x2023, 0x2024, 0x2025, 0x2026, 0x2029,
    ];
    for (code, expected) in codes.iter().zip(expected.iter()) {
        assert_eq!(code.code(), *expected);
    }
    for (i, left) in codes.iter().enumerate() {
        for right in codes.iter().skip(i + 1) {
            assert_ne!(left.code(), right.code());
        }
    }
}

#[test]
fn deduped_201f_variants_map_to_distinct_registered_codes() {
    let mismatch = RuntimeError::AdmissionCapabilityCountMismatch {
        required_count: 3,
        granted_count: 4,
    };
    let exhausted = RuntimeError::IntrospectionEpochExhausted;
    assert_eq!(mismatch.diagnostic_code(), DiagnosticCode::new(0x201F));
    assert_eq!(exhausted.diagnostic_code(), DiagnosticCode::new(0x2029));
    assert_ne!(mismatch.diagnostic_code(), exhausted.diagnostic_code());
    assert_eq!(
        mismatch.symbolic_code().as_str(),
        "ADMISSION_CAPABILITY_COUNT_MISMATCH"
    );
    assert_eq!(
        exhausted.symbolic_code().as_str(),
        "INTROSPECTION_EPOCH_EXHAUSTED"
    );
    assert_eq!(
        DiagnosticCode::from_str("E201F"),
        Ok(DiagnosticCode::new(0x201F))
    );
    assert_eq!(
        DiagnosticCode::from_str("E2029"),
        Ok(DiagnosticCode::new(0x2029))
    );
}

#[test]
fn stale_attempt_preserves_exact_diagnostic_and_runtime_codes() {
    for (incoming, current) in [(1, 2), (7, 8), (u16::MAX - 1, u16::MAX)] {
        let error = RuntimeError::StaleAttempt { incoming, current };
        assert_eq!(error.diagnostic_code(), DiagnosticCode::new(0x200B));
        assert_eq!(error.runtime_code(), Some("ACTION_FAILED"));
    }
}
