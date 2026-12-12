#![forbid(unsafe_code)]

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use proptest::prelude::*;

use vb_core::Taint;
use vb_core::capability::{Capability, CapabilitySet};
use vb_core::diagnostic::{CodeCategory, DiagnosticCode};
use vb_core::errors::CoreError;
use vb_core::ids::{ActionId, RunId, WorkflowDigest};
use vb_runtime::RuntimeError;
use vb_storage::JournalError;

fn hash_of<T: Hash>(value: &T) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

fn arb_diagnostic_code() -> impl Strategy<Value = DiagnosticCode> {
    (0_u16..=u16::MAX).prop_map(DiagnosticCode::new)
}

fn arb_code_category() -> impl Strategy<Value = CodeCategory> {
    prop_oneof![
        Just(CodeCategory::Schema),
        Just(CodeCategory::Reference),
        Just(CodeCategory::ControlFlow),
        Just(CodeCategory::TypeTaint),
        Just(CodeCategory::Gate),
        Just(CodeCategory::ContractDiscovery),
        Just(CodeCategory::Compilation),
        Just(CodeCategory::WorkflowIr),
        Just(CodeCategory::Expression),
        Just(CodeCategory::Accessor),
        Just(CodeCategory::Lowering),
        Just(CodeCategory::Storage),
        Just(CodeCategory::Runtime),
        Just(CodeCategory::Ipc),
        Just(CodeCategory::Lifecycle),
        Just(CodeCategory::RuntimeBoundary),
        Just(CodeCategory::Internal),
    ]
}

const UNSUPPORTED_OPERATIONS: &[&str] = &[
    "load_artifact",
    "store_artifact",
    "admit_run",
    "cancel_run",
    "migrate_shard",
    "replay_journal",
    "register_timer",
    "fire_timer",
    "drain_queue",
    "seal_snapshot",
];

fn arb_static_op() -> impl Strategy<Value = &'static str> {
    proptest::sample::select(UNSUPPORTED_OPERATIONS)
}

fn arb_taint() -> impl Strategy<Value = Taint> {
    prop_oneof![
        Just(Taint::Clean),
        Just(Taint::DerivedFromSecret),
        Just(Taint::Secret),
        Just(Taint::Random),
        Just(Taint::TimeDependent),
    ]
}

fn arb_runtime_error() -> impl Strategy<Value = RuntimeError> {
    prop_oneof![
        Just(RuntimeError::QueueFull),
        Just(RuntimeError::RunNotFound),
        Just(RuntimeError::RunAlreadyExists),
        Just(RuntimeError::ShutdownInProgress),
        Just(RuntimeError::JournalPoisoned),
        Just(RuntimeError::UnsupportedAsyncStrictAck),
        Just(RuntimeError::FramePoolUnavailable),
        Just(RuntimeError::InvalidActionCompletion),
        Just(RuntimeError::InvalidTimerFire),
        Just(RuntimeError::UnsupportedFullRecoveryHydration),
        Just(RuntimeError::InvalidRecoveryHydration),
        Just(RuntimeError::ActiveRunCapacityZero),
        Just(RuntimeError::EncodeFailed),
        Just(RuntimeError::SecretResultNotAllowed),
        (any::<u32>()).prop_map(|shard| RuntimeError::ShardNotFound { shard }),
        Just(RuntimeError::MigrateSelf),
        (any::<usize>()).prop_map(|capacity| RuntimeError::ActiveRunCapacityExceeded { capacity }),
        (any::<usize>()).prop_map(|capacity| RuntimeError::JournalFull { capacity }),
        arb_static_op().prop_map(|operation| RuntimeError::UnsupportedOperation { operation }),
        Just(RuntimeError::Core {
            source: Box::new(CoreError::QueueFull),
        }),
        Just(RuntimeError::StorageJournalAppend {
            source: Arc::new(JournalError::QueueFull),
        }),
        Just(RuntimeError::AdmissionHeaderPersistenceFailed {
            source: Arc::new(JournalError::WriteLockPoisoned),
        }),
        (any::<usize>(), any::<usize>()).prop_map(|(capacity, max)| {
            RuntimeError::CommandQueueCapacityExceeded { capacity, max }
        }),
        (any::<u16>(), any::<u16>())
            .prop_map(|(incoming, current)| RuntimeError::StaleAttempt { incoming, current }),
        (any::<u16>(), any::<u16>())
            .prop_map(|(attempt, max)| RuntimeError::AttemptBeyondMax { attempt, max }),
        (any::<u32>(), any::<u32>())
            .prop_map(|(size, max)| RuntimeError::IpcPayloadSizeExceeded { size, max }),
        (any::<u32>(), any::<u32>()).prop_map(|(declared, actual)| {
            RuntimeError::ActionOutputLengthMismatch { declared, actual }
        }),
        (any::<u32>(), any::<u32>())
            .prop_map(|(size, max)| RuntimeError::ActionOutputTooLarge { size, max }),
        (any::<u64>(), any::<u64>())
            .prop_map(|(size, max)| { RuntimeError::ActionOutputBlobTooLarge { size, max } }),
        (arb_taint(), arb_taint()).prop_map(|(required, supplied)| {
            RuntimeError::ActionTaintDowngrade { required, supplied }
        }),
        Just(RuntimeError::EngineDriveFailed {
            run: RunId::new(1),
            source: Box::new(CoreError::InternalInvariantViolation { reason: "p".into() }),
        }),
        (any::<[u8; 32]>()).prop_map(|bytes| RuntimeError::AdmissionArtifactNotFound {
            digest: WorkflowDigest::from_bytes(bytes),
        }),
        (any::<[u8; 32]>()).prop_map(|bytes| RuntimeError::AdmissionArtifactInvalid {
            digest: WorkflowDigest::from_bytes(bytes),
        }),
        (any::<[u8; 32]>(), any::<[u8; 32]>()).prop_map(|(requested, found)| {
            RuntimeError::AdmissionArtifactDigestMismatch {
                requested: WorkflowDigest::from_bytes(requested),
                found: WorkflowDigest::from_bytes(found),
            }
        }),
        (any::<[u8; 32]>()).prop_map(|bytes| RuntimeError::AdmissionArtifactStale {
            digest: WorkflowDigest::from_bytes(bytes),
        }),
        (any::<[u8; 32]>(), any::<[u8; 32]>(), any::<[u8; 32]>()).prop_map(
            |(requested, record, envelope)| RuntimeError::AdmissionDigestMismatch {
                requested: WorkflowDigest::from_bytes(requested),
                record: WorkflowDigest::from_bytes(record),
                envelope: WorkflowDigest::from_bytes(envelope),
            },
        ),
        (any::<u16>(), any::<u16>(), any::<u16>()).prop_map(
            |(action, required_action, granted_action)| {
                RuntimeError::AdmissionCapabilityDenied {
                    action: ActionId::new(action),
                    required: Capability::new(
                        Box::from("required"),
                        ActionId::new(required_action),
                    ),
                    granted: CapabilitySet::from_grants(Box::new([Capability::new(
                        Box::from("granted"),
                        ActionId::new(granted_action),
                    )])),
                }
            }
        ),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    #[test]
    fn diagnostic_code_reflexivity_axiom(samples in proptest::collection::vec(arb_diagnostic_code(), 0..100)) {
        for a in &samples {
            prop_assert_eq!(*a == *a, true);
        }
    }

    #[test]
    fn diagnostic_code_symmetry_axiom(samples in proptest::collection::vec(arb_diagnostic_code(), 0..100)) {
        for a in &samples {
            for b in &samples {
                if *a == *b {
                    prop_assert_eq!(*b == *a, true);
                }
            }
        }
    }

    #[test]
    fn diagnostic_code_transitivity_axiom(
        samples in proptest::collection::vec(arb_diagnostic_code(), 0..20)
    ) {
        for a in &samples {
            for b in &samples {
                for c in &samples {
                    if *a == *b && *b == *c {
                        prop_assert_eq!(*a == *c, true);
                    }
                }
            }
        }
    }

    #[test]
    fn diagnostic_code_hash_anti_symmetry(samples in proptest::collection::vec(arb_diagnostic_code(), 0..100)) {
        for a in &samples {
            for b in &samples {
                if *a == *b {
                    prop_assert_eq!(hash_of(a), hash_of(b));
                }
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    #[test]
    fn code_category_reflexivity_axiom(samples in proptest::collection::vec(arb_code_category(), 0..100)) {
        for a in &samples {
            prop_assert_eq!(*a == *a, true);
        }
    }

    #[test]
    fn code_category_symmetry_axiom(samples in proptest::collection::vec(arb_code_category(), 0..100)) {
        for a in &samples {
            for b in &samples {
                if *a == *b {
                    prop_assert_eq!(*b == *a, true);
                }
            }
        }
    }

    #[test]
    fn code_category_transitivity_axiom(
        samples in proptest::collection::vec(arb_code_category(), 0..20)
    ) {
        for a in &samples {
            for b in &samples {
                for c in &samples {
                    if *a == *b && *b == *c {
                        prop_assert_eq!(*a == *c, true);
                    }
                }
            }
        }
    }

    #[test]
    fn code_category_hash_anti_symmetry(samples in proptest::collection::vec(arb_code_category(), 0..100)) {
        for a in &samples {
            for b in &samples {
                if *a == *b {
                    prop_assert_eq!(hash_of(a), hash_of(b));
                }
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    #[test]
    fn runtime_error_reflexivity_axiom(
        samples in proptest::collection::vec(arb_runtime_error(), 0..100)
    ) {
        for a in &samples {
            prop_assert_eq!(a == a, true);
        }
    }

    #[test]
    fn runtime_error_symmetry_axiom(
        samples in proptest::collection::vec(arb_runtime_error(), 0..100)
    ) {
        for a in &samples {
            for b in &samples {
                if a == b {
                    prop_assert_eq!(b == a, true);
                }
            }
        }
    }

    #[test]
    fn runtime_error_transitivity_axiom(
        samples in proptest::collection::vec(arb_runtime_error(), 0..20)
    ) {
        for a in &samples {
            for b in &samples {
                for c in &samples {
                    if a == b && b == c {
                        prop_assert_eq!(a == c, true);
                    }
                }
            }
        }
    }
}

#[test]
fn runtime_error_shard_not_found_field_equality() {
    for shard_a in 0u32..8 {
        for shard_b in 0u32..8 {
            let a = RuntimeError::ShardNotFound { shard: shard_a };
            let b = RuntimeError::ShardNotFound { shard: shard_b };
            if shard_a == shard_b {
                assert_eq!(
                    a, b,
                    "ShardNotFound {{ shard: {shard_a} }} must equal ShardNotFound {{ shard: {shard_b} }} when shard fields match"
                );
            } else {
                assert_ne!(
                    a, b,
                    "ShardNotFound {{ shard: {shard_a} }} must not equal ShardNotFound {{ shard: {shard_b} }} when shard fields differ"
                );
            }
        }
    }
}
