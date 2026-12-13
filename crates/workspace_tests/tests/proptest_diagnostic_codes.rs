#![forbid(unsafe_code)]

use proptest::prelude::*;

use vb_core::DiagnosticCode;
use vb_core::diagnostic::CODE_REGISTRY;
use vb_runtime::RuntimeError;

#[derive(Debug, Clone, Copy)]
struct FrozenCode {
    name: &'static str,
    expected: u16,
    actual: DiagnosticCode,
}

const RUNTIME_ERROR_CODES: &[FrozenCode] = &[
    FrozenCode {
        name: "QUEUE_FULL_CODE",
        expected: 0x2001,
        actual: RuntimeError::QUEUE_FULL_CODE,
    },
    FrozenCode {
        name: "RUN_NOT_FOUND_CODE",
        expected: 0x2002,
        actual: RuntimeError::RUN_NOT_FOUND_CODE,
    },
    FrozenCode {
        name: "ACTIVE_RUN_CAPACITY_EXCEEDED_CODE",
        expected: 0x2003,
        actual: RuntimeError::ACTIVE_RUN_CAPACITY_EXCEEDED_CODE,
    },
    FrozenCode {
        name: "RUN_ALREADY_EXISTS_CODE",
        expected: 0x2004,
        actual: RuntimeError::RUN_ALREADY_EXISTS_CODE,
    },
    FrozenCode {
        name: "UNSUPPORTED_OPERATION_CODE",
        expected: 0x2005,
        actual: RuntimeError::UNSUPPORTED_OPERATION_CODE,
    },
    FrozenCode {
        name: "SHUTDOWN_IN_PROGRESS_CODE",
        expected: 0x2006,
        actual: RuntimeError::SHUTDOWN_IN_PROGRESS_CODE,
    },
    FrozenCode {
        name: "JOURNAL_POISONED_CODE",
        expected: 0x2007,
        actual: RuntimeError::JOURNAL_POISONED_CODE,
    },
    FrozenCode {
        name: "STORAGE_JOURNAL_APPEND_FAILED_CODE",
        expected: 0x2008,
        actual: RuntimeError::STORAGE_JOURNAL_APPEND_FAILED_CODE,
    },
    FrozenCode {
        name: "JOURNAL_FULL_CODE",
        expected: 0x201E,
        actual: RuntimeError::JOURNAL_FULL_CODE,
    },
    FrozenCode {
        name: "ADMISSION_HEADER_PERSISTENCE_FAILED_CODE",
        expected: 0x2015,
        actual: RuntimeError::ADMISSION_HEADER_PERSISTENCE_FAILED_CODE,
    },
    FrozenCode {
        name: "UNSUPPORTED_ASYNC_STRICT_ACK_CODE",
        expected: 0x2009,
        actual: RuntimeError::UNSUPPORTED_ASYNC_STRICT_ACK_CODE,
    },
    FrozenCode {
        name: "FRAME_POOL_UNAVAILABLE_CODE",
        expected: 0x200A,
        actual: RuntimeError::FRAME_POOL_UNAVAILABLE_CODE,
    },
    FrozenCode {
        name: "INVALID_ACTION_COMPLETION_CODE",
        expected: 0x200B,
        actual: RuntimeError::INVALID_ACTION_COMPLETION_CODE,
    },
    FrozenCode {
        name: "INVALID_TIMER_FIRE_CODE",
        expected: 0x200C,
        actual: RuntimeError::INVALID_TIMER_FIRE_CODE,
    },
    FrozenCode {
        name: "UNSUPPORTED_FULL_RECOVERY_HYDRATION_CODE",
        expected: 0x200D,
        actual: RuntimeError::UNSUPPORTED_FULL_RECOVERY_HYDRATION_CODE,
    },
    FrozenCode {
        name: "INVALID_RECOVERY_HYDRATION_CODE",
        expected: 0x200E,
        actual: RuntimeError::INVALID_RECOVERY_HYDRATION_CODE,
    },
    FrozenCode {
        name: "COMMAND_QUEUE_CAPACITY_EXCEEDED_CODE",
        expected: 0x200F,
        actual: RuntimeError::COMMAND_QUEUE_CAPACITY_EXCEEDED_CODE,
    },
    FrozenCode {
        name: "ACTIVE_RUN_CAPACITY_ZERO_CODE",
        expected: 0x2010,
        actual: RuntimeError::ACTIVE_RUN_CAPACITY_ZERO_CODE,
    },
    FrozenCode {
        name: "ADMISSION_ARTIFACT_NOT_FOUND_CODE",
        expected: 0x2011,
        actual: RuntimeError::ADMISSION_ARTIFACT_NOT_FOUND_CODE,
    },
    FrozenCode {
        name: "ADMISSION_CAPABILITY_DENIED_CODE",
        expected: 0x2012,
        actual: RuntimeError::ADMISSION_CAPABILITY_DENIED_CODE,
    },
    FrozenCode {
        name: "ADMISSION_ARTIFACT_INVALID_CODE",
        expected: 0x2014,
        actual: RuntimeError::ADMISSION_ARTIFACT_INVALID_CODE,
    },
    FrozenCode {
        name: "ENCODE_FAILED_CODE",
        expected: 0x2013,
        actual: RuntimeError::ENCODE_FAILED_CODE,
    },
    FrozenCode {
        name: "SECRET_RESULT_NOT_ALLOWED_CODE",
        expected: 0x2016,
        actual: RuntimeError::SECRET_RESULT_NOT_ALLOWED_CODE,
    },
    FrozenCode {
        name: "IPC_PAYLOAD_SIZE_EXCEEDED_CODE",
        expected: 0x2017,
        actual: RuntimeError::IPC_PAYLOAD_SIZE_EXCEEDED_CODE,
    },
    FrozenCode {
        name: "ADMISSION_ARTIFACT_DIGEST_MISMATCH_CODE",
        expected: 0x2018,
        actual: RuntimeError::ADMISSION_ARTIFACT_DIGEST_MISMATCH_CODE,
    },
    FrozenCode {
        name: "ADMISSION_ARTIFACT_STALE_CODE",
        expected: 0x2019,
        actual: RuntimeError::ADMISSION_ARTIFACT_STALE_CODE,
    },
    FrozenCode {
        name: "ADMISSION_DIGEST_MISMATCH_CODE",
        expected: 0x201A,
        actual: RuntimeError::ADMISSION_DIGEST_MISMATCH_CODE,
    },
    FrozenCode {
        name: "ENGINE_DRIVE_FAILED_CODE",
        expected: 0x201B,
        actual: RuntimeError::ENGINE_DRIVE_FAILED_CODE,
    },
    FrozenCode {
        name: "SHARD_NOT_FOUND_CODE",
        expected: 0x201C,
        actual: RuntimeError::SHARD_NOT_FOUND_CODE,
    },
    FrozenCode {
        name: "MIGRATE_SELF_CODE",
        expected: 0x201D,
        actual: RuntimeError::MIGRATE_SELF_CODE,
    },
];

const RUNTIME_ERROR_CODE_PAIRS: &[(&str, DiagnosticCode)] = &[
    ("QUEUE_FULL_CODE", RuntimeError::QUEUE_FULL_CODE),
    ("RUN_NOT_FOUND_CODE", RuntimeError::RUN_NOT_FOUND_CODE),
    (
        "ACTIVE_RUN_CAPACITY_EXCEEDED_CODE",
        RuntimeError::ACTIVE_RUN_CAPACITY_EXCEEDED_CODE,
    ),
    (
        "RUN_ALREADY_EXISTS_CODE",
        RuntimeError::RUN_ALREADY_EXISTS_CODE,
    ),
    (
        "UNSUPPORTED_OPERATION_CODE",
        RuntimeError::UNSUPPORTED_OPERATION_CODE,
    ),
    (
        "SHUTDOWN_IN_PROGRESS_CODE",
        RuntimeError::SHUTDOWN_IN_PROGRESS_CODE,
    ),
    ("JOURNAL_POISONED_CODE", RuntimeError::JOURNAL_POISONED_CODE),
    (
        "STORAGE_JOURNAL_APPEND_FAILED_CODE",
        RuntimeError::STORAGE_JOURNAL_APPEND_FAILED_CODE,
    ),
    ("JOURNAL_FULL_CODE", RuntimeError::JOURNAL_FULL_CODE),
    (
        "ADMISSION_HEADER_PERSISTENCE_FAILED_CODE",
        RuntimeError::ADMISSION_HEADER_PERSISTENCE_FAILED_CODE,
    ),
    (
        "UNSUPPORTED_ASYNC_STRICT_ACK_CODE",
        RuntimeError::UNSUPPORTED_ASYNC_STRICT_ACK_CODE,
    ),
    (
        "FRAME_POOL_UNAVAILABLE_CODE",
        RuntimeError::FRAME_POOL_UNAVAILABLE_CODE,
    ),
    (
        "INVALID_ACTION_COMPLETION_CODE",
        RuntimeError::INVALID_ACTION_COMPLETION_CODE,
    ),
    (
        "INVALID_TIMER_FIRE_CODE",
        RuntimeError::INVALID_TIMER_FIRE_CODE,
    ),
    (
        "UNSUPPORTED_FULL_RECOVERY_HYDRATION_CODE",
        RuntimeError::UNSUPPORTED_FULL_RECOVERY_HYDRATION_CODE,
    ),
    (
        "INVALID_RECOVERY_HYDRATION_CODE",
        RuntimeError::INVALID_RECOVERY_HYDRATION_CODE,
    ),
    (
        "COMMAND_QUEUE_CAPACITY_EXCEEDED_CODE",
        RuntimeError::COMMAND_QUEUE_CAPACITY_EXCEEDED_CODE,
    ),
    (
        "ACTIVE_RUN_CAPACITY_ZERO_CODE",
        RuntimeError::ACTIVE_RUN_CAPACITY_ZERO_CODE,
    ),
    (
        "ADMISSION_ARTIFACT_NOT_FOUND_CODE",
        RuntimeError::ADMISSION_ARTIFACT_NOT_FOUND_CODE,
    ),
    (
        "ADMISSION_CAPABILITY_DENIED_CODE",
        RuntimeError::ADMISSION_CAPABILITY_DENIED_CODE,
    ),
    (
        "ADMISSION_ARTIFACT_INVALID_CODE",
        RuntimeError::ADMISSION_ARTIFACT_INVALID_CODE,
    ),
    ("ENCODE_FAILED_CODE", RuntimeError::ENCODE_FAILED_CODE),
    (
        "SECRET_RESULT_NOT_ALLOWED_CODE",
        RuntimeError::SECRET_RESULT_NOT_ALLOWED_CODE,
    ),
    (
        "IPC_PAYLOAD_SIZE_EXCEEDED_CODE",
        RuntimeError::IPC_PAYLOAD_SIZE_EXCEEDED_CODE,
    ),
    (
        "ADMISSION_ARTIFACT_DIGEST_MISMATCH_CODE",
        RuntimeError::ADMISSION_ARTIFACT_DIGEST_MISMATCH_CODE,
    ),
    (
        "ADMISSION_ARTIFACT_STALE_CODE",
        RuntimeError::ADMISSION_ARTIFACT_STALE_CODE,
    ),
    (
        "ADMISSION_DIGEST_MISMATCH_CODE",
        RuntimeError::ADMISSION_DIGEST_MISMATCH_CODE,
    ),
    (
        "ENGINE_DRIVE_FAILED_CODE",
        RuntimeError::ENGINE_DRIVE_FAILED_CODE,
    ),
    ("SHARD_NOT_FOUND_CODE", RuntimeError::SHARD_NOT_FOUND_CODE),
    ("MIGRATE_SELF_CODE", RuntimeError::MIGRATE_SELF_CODE),
];

const WAVE_15_COUNT: usize = 30;

#[test]
fn diagnostic_code_uniqueness_pairwise() {
    assert_eq!(
        RUNTIME_ERROR_CODES.len(),
        WAVE_15_COUNT,
        "wave-15 constant count drifted; update RUNTIME_ERROR_CODES and RUNTIME_ERROR_CODE_PAIRS in lockstep"
    );
    for (i, left) in RUNTIME_ERROR_CODES.iter().enumerate() {
        for right in RUNTIME_ERROR_CODES.iter().skip(i.saturating_add(1)) {
            assert_ne!(
                left.actual.code(),
                right.actual.code(),
                "wave-15 collision: RuntimeError::{left_name} (0x{left_code:04X}) and RuntimeError::{right_name} (0x{right_code:04X}) share a discriminant; uniqueness contract violated",
                left_name = left.name,
                left_code = left.actual.code(),
                right_name = right.name,
                right_code = right.actual.code(),
            );
        }
    }
}

#[test]
fn diagnostic_code_stability_against_frozen_baseline() {
    for row in RUNTIME_ERROR_CODES {
        assert_eq!(
            row.actual.code(),
            row.expected,
            "wave-15 drift: RuntimeError::{name} is 0x{actual:04X} but frozen baseline says 0x{expected:04X}. Update crates/vb_runtime/src/diagnostics_baseline.txt and verify the registry entry at crates/vb_core/src/diagnostic.rs CODE_REGISTRY if this change is intentional.",
            name = row.name,
            actual = row.actual.code(),
            expected = row.expected,
        );
    }
}

#[allow(clippy::absurd_extreme_comparisons)]
#[test]
fn diagnostic_code_range_and_pairwise_uniqueness() {
    const WAVE_15_LOW: u16 = 0x2001;
    const WAVE_15_HIGH: u16 = 0x201E;
    const RESERVED_SYSTEM_LOW_U32: u32 = 0xFFFF_0000_u32;

    for row in RUNTIME_ERROR_CODES {
        let discriminant = row.actual.code();
        assert!(
            discriminant <= u16::MAX,
            "wave-15 range violation: RuntimeError::{name} discriminant 0x{discriminant:04X} exceeds u16::MAX",
            name = row.name,
            discriminant = discriminant,
        );
        assert!(
            (WAVE_15_LOW..=WAVE_15_HIGH).contains(&discriminant),
            "wave-15 range violation: RuntimeError::{name} discriminant 0x{discriminant:04X} falls outside the declared runtime-code range 0x2001..=0x201E",
            name = row.name,
            discriminant = discriminant,
        );
        assert!(
            u32::from(discriminant) < RESERVED_SYSTEM_LOW_U32,
            "reserved system range violation: RuntimeError::{name} discriminant 0x{discriminant:04X} falls in reserved system range 0x{lo:04X}..=0xFFFF_FFFF",
            name = row.name,
            discriminant = discriminant,
            lo = RESERVED_SYSTEM_LOW_U32,
        );
    }

    for (i, left) in RUNTIME_ERROR_CODES.iter().enumerate() {
        for right in RUNTIME_ERROR_CODES.iter().skip(i.saturating_add(1)) {
            assert_ne!(
                left.actual.code(),
                right.actual.code(),
                "wave-15 range collision: RuntimeError::{left_name} (0x{left:04X}) and RuntimeError::{right_name} (0x{right:04X}) both fall in the wave-15 runtime-code range but share a discriminant",
                left_name = left.name,
                right_name = right.name,
                left = left.actual.code(),
                right = right.actual.code(),
            );
        }
    }
}

#[test]
fn diagnostic_code_registry_cross_check() {
    for row in RUNTIME_ERROR_CODES {
        let discriminant = row.actual.code();
        let mut matches: usize = 0;
        for entry in CODE_REGISTRY {
            if entry.numeric == discriminant {
                matches = matches.saturating_add(1);
            }
        }
        assert_eq!(
            matches,
            1,
            "wave-15 ↔ registry bijection violation: RuntimeError::{name} (0x{discriminant:04X}) maps to {matches} CODE_REGISTRY entries; expected exactly 1. Update crates/vb_core/src/diagnostic.rs CODE_REGISTRY.",
            name = row.name,
            discriminant = discriminant,
            matches = matches,
        );
    }

    for (i, left) in CODE_REGISTRY.iter().enumerate() {
        for right in CODE_REGISTRY.iter().skip(i.saturating_add(1)) {
            assert_ne!(
                left.numeric,
                right.numeric,
                "CODE_REGISTRY bijection violation: {left_sym} (0x{left_num:04X}) and {right_sym} (0x{right_num:04X}) share a numeric discriminant; the registry must be a bijection",
                left_sym = left.symbolic,
                left_num = left.numeric,
                right_sym = right.symbolic,
                right_num = right.numeric,
            );
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    #[test]
    fn diagnostic_code_constructor_round_trip(u in any::<u16>()) {
        let code = DiagnosticCode::new(u);
        prop_assert_eq!(code.code(), u);
        prop_assert_eq!(code, DiagnosticCode::new(u));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    #[test]
    fn diagnostic_code_proptest_pairwise_sweep(
        (left_name, left_code) in proptest::sample::select(RUNTIME_ERROR_CODE_PAIRS),
        (right_name, right_code) in proptest::sample::select(RUNTIME_ERROR_CODE_PAIRS),
    ) {
        if left_name == right_name {
            prop_assert_eq!(left_code, right_code);
        } else {
            prop_assert_ne!(
                left_code,
                right_code,
                "proptest sweep collision: {ln} (0x{lo:04X}) and {rn} (0x{ro:04X}) share a discriminant",
                ln = left_name,
                rn = right_name,
                lo = left_code.code(),
                ro = right_code.code(),
            );
        }
    }
}
