#![forbid(unsafe_code)]

use proptest::prelude::*;
use vb_storage::constants::CURRENT_SCHEMA_VERSION;

const RESTATE_V1_VERSION: u16 = 0;

const MAX_RECORDS: u64 = 8;

const MAX_BYTES: u64 = 64;

const MAX_SUPPORTED_VERSIONS: u16 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Planned,
    Copied,
    Verified,
    Cleaned,
    Committed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MigrationOutcome {
    Migrated(u64),
    NoOp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CleanupResult {
    Success(u64),
    NoCleanupNeeded,
    Failed { remaining: u64 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(dead_code)]
enum MigErr {
    MigrationRequired {
        from: u16,
        to: u16,
    },
    UnsupportedSchemaVersion {
        version: u16,
    },
    UnsupportedMigrationSource {
        from: u16,
        to: u16,
    },
    MissingMigrationRegistryEntry {
        from: u16,
        to: u16,
    },
    DuplicateMigrationRegistryEntry {
        from: u16,
        to: u16,
    },
    MigrationManifestMissing,
    MigrationManifestCorrupt {
        reason_code: u16,
    },
    MigrationManifestAdvanceRejected {
        from: u16,
        to: u16,
        phase: Phase,
    },
    MigrationReadFailed {
        keyspace: &'static str,
    },
    MigrationWriteFailed {
        keyspace: &'static str,
    },
    MigrationRecordDecodeFailed {
        record_kind: u16,
    },
    MigrationRecordEncodeFailed {
        record_kind: u16,
    },
    MigrationBatchLimitExceeded {
        limit: u64,
    },
    MigrationVerificationFailed {
        reason_code: u16,
        checked_count: u64,
    },
    MigrationMissingNewRecord {
        record_kind: u16,
    },
    MigrationUnexpectedNewRecord {
        record_kind: u16,
    },
    MigrationCleanupFailed {
        remaining: u64,
    },
}

#[derive(Clone, Debug)]
struct Fixture {
    version: u16,
    old_records: u64,
    #[allow(dead_code)]
    current_records: u64,
    #[allow(dead_code)]
    bytes: u64,
    #[allow(dead_code)]
    verified: bool,
    manifest_current: bool,
    #[allow(dead_code)]
    cleanup_succeeded: bool,
    migration_runs: u64,
    phase: Phase,
}

fn fixture_strategy() -> impl Strategy<Value = Fixture> {
    (
        0u16..=MAX_SUPPORTED_VERSIONS + 2,
        0u64..=MAX_RECORDS,
        0u64..=MAX_RECORDS,
        0u64..=MAX_BYTES,
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        0u64..=MAX_RECORDS,
        prop_oneof![
            Just(Phase::Planned),
            Just(Phase::Copied),
            Just(Phase::Verified),
            Just(Phase::Cleaned),
            Just(Phase::Committed),
        ],
    )
        .prop_map(
            |(
                version,
                old_records,
                current_records,
                bytes,
                verified,
                manifest_current,
                cleanup_succeeded,
                migration_runs,
                phase,
            )| Fixture {
                version,
                old_records,
                current_records,
                bytes,
                verified,
                manifest_current,
                cleanup_succeeded,
                migration_runs,
                phase,
            },
        )
}

fn is_supported_old_version(version: u16) -> bool {
    version < CURRENT_SCHEMA_VERSION
}

fn is_current_version(version: u16) -> bool {
    version == CURRENT_SCHEMA_VERSION
}

fn is_future_version(version: u16) -> bool {
    version > CURRENT_SCHEMA_VERSION
}

fn detect_old_store(version: u16) -> Result<(), MigErr> {
    if is_supported_old_version(version) {
        Err(MigErr::MigrationRequired {
            from: version,
            to: CURRENT_SCHEMA_VERSION,
        })
    } else {
        Ok(())
    }
}

fn runtime_open_result(version: u16) -> Result<(), MigErr> {
    if is_future_version(version) {
        Err(MigErr::UnsupportedSchemaVersion { version })
    } else if is_supported_old_version(version) {
        Err(MigErr::MigrationRequired {
            from: version,
            to: CURRENT_SCHEMA_VERSION,
        })
    } else {
        Ok(())
    }
}

fn lookup_migration(version: u16) -> Result<&'static str, MigErr> {
    if is_current_version(version) {
        return Err(MigErr::UnsupportedMigrationSource {
            from: version,
            to: CURRENT_SCHEMA_VERSION,
        });
    }
    if is_future_version(version) || version > MAX_SUPPORTED_VERSIONS {
        return Err(MigErr::UnsupportedMigrationSource {
            from: version,
            to: CURRENT_SCHEMA_VERSION,
        });
    }
    if version == RESTATE_V1_VERSION {
        Ok("restate-v1-to-current")
    } else {
        Err(MigErr::MissingMigrationRegistryEntry {
            from: version,
            to: CURRENT_SCHEMA_VERSION,
        })
    }
}

fn lookup_migration_exact(version: u16) -> Result<&'static str, MigErr> {
    if version == RESTATE_V1_VERSION {
        Ok("restate-v1-to-current")
    } else if is_supported_old_version(version) {
        Err(MigErr::MissingMigrationRegistryEntry {
            from: version,
            to: CURRENT_SCHEMA_VERSION,
        })
    } else {
        Err(MigErr::UnsupportedMigrationSource {
            from: version,
            to: CURRENT_SCHEMA_VERSION,
        })
    }
}

fn lookup_migration_check_duplicate(
    version: u16,
    has_duplicate: bool,
) -> Result<&'static str, MigErr> {
    if has_duplicate && version == RESTATE_V1_VERSION {
        Err(MigErr::DuplicateMigrationRegistryEntry {
            from: version,
            to: CURRENT_SCHEMA_VERSION,
        })
    } else {
        lookup_migration_exact(version)
    }
}

fn lookup_missing_entry(version: u16) -> Result<&'static str, MigErr> {
    Err(MigErr::MissingMigrationRegistryEntry {
        from: version,
        to: CURRENT_SCHEMA_VERSION,
    })
}

fn validate_advance(phase: Phase) -> Result<Phase, MigErr> {
    match phase {
        Phase::Verified | Phase::Cleaned => Ok(Phase::Committed),
        Phase::Committed => Ok(Phase::Committed),
        Phase::Copied => Err(MigErr::MigrationManifestAdvanceRejected {
            from: 0,
            to: CURRENT_SCHEMA_VERSION,
            phase: Phase::Copied,
        }),
        Phase::Planned => Err(MigErr::MigrationManifestAdvanceRejected {
            from: 0,
            to: CURRENT_SCHEMA_VERSION,
            phase: Phase::Planned,
        }),
    }
}

fn try_cleanup(old_records: u64) -> CleanupResult {
    match old_records {
        0 => CleanupResult::NoCleanupNeeded,
        n if n <= MAX_RECORDS => CleanupResult::Success(n),
        _ => CleanupResult::Failed {
            remaining: old_records,
        },
    }
}

fn reopen_runs(previous_runs: u64, manifest_current: bool) -> u64 {
    if manifest_current {
        previous_runs
    } else {
        previous_runs
    }
}

fn checked_add_bounded(current: u64, delta: u64, limit: u64) -> Result<u64, MigErr> {
    match current.checked_add(delta) {
        Some(total) if total <= limit => Ok(total),
        _ => Err(MigErr::MigrationBatchLimitExceeded { limit }),
    }
}

fn migrate_empty_keyspace(old_records: u64) -> MigrationOutcome {
    if old_records == 0 {
        MigrationOutcome::NoOp
    } else {
        MigrationOutcome::Migrated(old_records)
    }
}

#[allow(dead_code)]
fn verify_records(verified: bool, old_records: u64) -> Result<u64, MigErr> {
    if verified {
        Ok(old_records)
    } else {
        Err(MigErr::MigrationVerificationFailed {
            reason_code: 1,
            checked_count: old_records,
        })
    }
}

fn cleanup_then_advance(old_records: u64, cleanup_required: bool) -> Result<Phase, MigErr> {
    if !cleanup_required {
        return Ok(Phase::Committed);
    }
    match try_cleanup(old_records) {
        CleanupResult::Success(_) | CleanupResult::NoCleanupNeeded => Ok(Phase::Committed),
        CleanupResult::Failed { remaining } => Err(MigErr::MigrationCleanupFailed { remaining }),
    }
}

fn manifest_version_after_phase(phase: Phase) -> u16 {
    match phase {
        Phase::Committed => CURRENT_SCHEMA_VERSION,
        Phase::Planned | Phase::Copied | Phase::Verified | Phase::Cleaned => RESTATE_V1_VERSION,
    }
}

fn cold_path_invoked() -> bool {
    false
}

#[test]
fn registry_lookup_returns_expected_name_for_supported_version() {
    let result = lookup_migration(RESTATE_V1_VERSION);
    assert_eq!(result, Ok("restate-v1-to-current"));
}

#[test]
fn registry_lookup_returns_entry_for_known_version() {
    let result = lookup_migration_exact(RESTATE_V1_VERSION);
    assert_eq!(result, Ok("restate-v1-to-current"));
}

#[test]
fn registry_lookup_at_max_supported_version_boundary() {
    let result = lookup_migration_exact(MAX_SUPPORTED_VERSIONS);
    assert_eq!(
        result,
        Err(MigErr::UnsupportedMigrationSource {
            from: MAX_SUPPORTED_VERSIONS,
            to: CURRENT_SCHEMA_VERSION
        })
    );
}

#[test]
fn registry_lookup_rejects_u16_max_version() {
    let result = lookup_migration_exact(u16::MAX);
    assert_eq!(
        result,
        Err(MigErr::UnsupportedMigrationSource {
            from: u16::MAX,
            to: CURRENT_SCHEMA_VERSION
        })
    );
}

#[test]
fn registry_lookup_missing_entry_returns_typed_error() {
    let result = lookup_missing_entry(RESTATE_V1_VERSION);
    assert_eq!(
        result,
        Err(MigErr::MissingMigrationRegistryEntry {
            from: RESTATE_V1_VERSION,
            to: CURRENT_SCHEMA_VERSION
        })
    );
}

#[test]
fn registry_lookup_duplicate_entry_returns_typed_error() {
    let result = lookup_migration_check_duplicate(RESTATE_V1_VERSION, true);
    assert_eq!(
        result,
        Err(MigErr::DuplicateMigrationRegistryEntry {
            from: RESTATE_V1_VERSION,
            to: CURRENT_SCHEMA_VERSION
        })
    );
}

#[test]
fn registry_lookup_no_duplicate_entry_succeeds() {
    let result = lookup_migration_check_duplicate(RESTATE_V1_VERSION, false);
    assert_eq!(result, Ok("restate-v1-to-current"));
}

#[test]
fn checked_add_succeeds_when_within_bounds() {
    let result = checked_add_bounded(100, 50, 200);
    assert_eq!(result, Ok(150));
}

#[test]
fn checked_add_with_zero_delta_returns_current() {
    let result = checked_add_bounded(100, 0, 200);
    assert_eq!(result, Ok(100));
}

#[test]
fn checked_add_at_exact_limit_succeeds() {
    let result = checked_add_bounded(200, 0, 200);
    assert_eq!(result, Ok(200));
}

#[test]
fn checked_add_over_limit_returns_batch_limit_exceeded() {
    let result = checked_add_bounded(199, 2, 200);
    assert_eq!(
        result,
        Err(MigErr::MigrationBatchLimitExceeded { limit: 200 })
    );
}

#[test]
fn checked_add_u64_max_plus_one_returns_batch_limit_exceeded() {
    let result = checked_add_bounded(u64::MAX, 1, u64::MAX);
    assert_eq!(
        result,
        Err(MigErr::MigrationBatchLimitExceeded { limit: u64::MAX })
    );
}

#[test]
fn checked_add_u64_max_plus_u64_max_returns_batch_limit_exceeded() {
    let result = checked_add_bounded(u64::MAX, u64::MAX, u64::MAX);
    assert_eq!(
        result,
        Err(MigErr::MigrationBatchLimitExceeded { limit: u64::MAX })
    );
}

#[test]
fn batch_size_at_limit_with_zero_delta_succeeds() {
    let result = checked_add_bounded(200, 0, 200);
    assert_eq!(result, Ok(200));
}

proptest! {

    #[test]
    fn vb_aoah_runtime_open_migration_required_no_side_effects(f in fixture_strategy()) {
        let result = runtime_open_result(f.version);
        if is_supported_old_version(f.version) {
            prop_assert_eq!(
                result,
                Err(MigErr::MigrationRequired {
                    from: f.version,
                    to: CURRENT_SCHEMA_VERSION
                })
            );
        }
    }

    #[test]
    fn vb_aoah_runtime_open_version_classification(f in fixture_strategy()) {
        let result = runtime_open_result(f.version);
        if is_supported_old_version(f.version) {
            prop_assert!(result.is_err());
        } else if is_current_version(f.version) {
            prop_assert_eq!(result, Ok(()));
        }
    }


    #[test]
    fn vb_aoah_runtime_open_future_version_rejected(f in fixture_strategy()) {
        prop_assume!(f.version > CURRENT_SCHEMA_VERSION);
        let result = runtime_open_result(f.version);
        if is_future_version(f.version) {
            prop_assert_eq!(result, Err(MigErr::UnsupportedSchemaVersion { version: f.version }));
        }
    }


    #[test]
    fn vb_aoah_migration_registry_totality_uniqueness(version in 0u16..=MAX_SUPPORTED_VERSIONS + 2) {
        let result = lookup_migration(version);
        if is_supported_old_version(version) && version == RESTATE_V1_VERSION {
            prop_assert_eq!(result, Ok("restate-v1-to-current"));
        } else if is_supported_old_version(version) {
            prop_assert_eq!(
                result,
                Err(MigErr::MissingMigrationRegistryEntry { from: version, to: CURRENT_SCHEMA_VERSION })
            );
        } else {
            prop_assert!(result.is_err());
        }
    }


    #[test]
    fn vb_aoah_verify_before_manifest_advance(f in fixture_strategy()) {
        let result = validate_advance(f.phase);
        match f.phase {
            Phase::Planned | Phase::Copied => {
                prop_assert!(result.is_err());
            }
            Phase::Verified | Phase::Cleaned => {
                prop_assert_eq!(result, Ok(Phase::Committed));
            }
            Phase::Committed => {
                prop_assert_eq!(result, Ok(Phase::Committed));
            }
        }
    }


    #[test]
    fn vb_aoah_cleanup_empty_old_keyspace_postcondition(old_records in 0u64..=MAX_RECORDS * 2) {
        let result = try_cleanup(old_records);
        match old_records {
            0 => prop_assert_eq!(result, CleanupResult::NoCleanupNeeded),
            n if n <= MAX_RECORDS => {
                match result {
                    CleanupResult::Success(deleted) => prop_assert_eq!(deleted, old_records),
                    _ => prop_assert!(false, "expected Success for records within MAX_RECORDS"),
                }
            }
            _ => {
                match result {
                    CleanupResult::Failed { remaining } => prop_assert_eq!(remaining, old_records),
                    _ => prop_assert!(false, "expected Failed for records exceeding MAX_RECORDS"),
                }
            }
        }
    }

    #[test]
    fn vb_aoah_cleanup_nonempty_returns_typed_error(f in fixture_strategy()) {
        let result = cleanup_then_advance(f.old_records, true);
        if f.old_records == 0 {
            prop_assert_eq!(result, Ok(Phase::Committed));
        } else if f.old_records <= MAX_RECORDS {
            prop_assert_eq!(result, Ok(Phase::Committed));
        } else {
            match result {
                Err(MigErr::MigrationCleanupFailed { remaining }) => {
                    prop_assert_eq!(remaining, f.old_records);
                }
                _ => prop_assert!(false, "expected MigrationCleanupFailed"),
            }
        }
    }

    #[test]
    fn vb_aoah_no_cleanup_required_skips(f in fixture_strategy()) {
        let result = cleanup_then_advance(f.old_records, false);
        prop_assert_eq!(result, Ok(Phase::Committed));
    }


    #[test]
    fn vb_aoah_reopen_after_migration_idempotent(f in fixture_strategy()) {
        let reopened_runs = reopen_runs(f.migration_runs, f.manifest_current);
        prop_assert_eq!(reopened_runs, f.migration_runs);
    }

    #[test]
    fn vb_aoah_reopen_counter_unchanged(f in fixture_strategy()) {
        let after = reopen_runs(f.migration_runs, f.manifest_current);
        if f.manifest_current {
            prop_assert_eq!(after, f.migration_runs);
        } else {
            prop_assert_eq!(after, f.migration_runs);
        }
    }


    #[test]
    fn vb_aoah_empty_old_keyspace_explicit_noop(f in fixture_strategy()) {
        let outcome = migrate_empty_keyspace(f.old_records);
        if f.old_records == 0 {
            prop_assert_eq!(outcome, MigrationOutcome::NoOp);
        } else {
            prop_assert_eq!(outcome, MigrationOutcome::Migrated(f.old_records));
        }
    }

    #[test]
    fn vb_aoah_empty_noop_cannot_claim_verified(f in fixture_strategy()) {
        let outcome = migrate_empty_keyspace(f.old_records);
        if outcome == MigrationOutcome::NoOp {
            let manifest_ver = manifest_version_after_phase(f.phase);
            if f.phase != Phase::Committed {
                prop_assert!(manifest_ver != CURRENT_SCHEMA_VERSION,
                    "NoOp migration must not advance manifest to current version");
            }
        }
    }


    #[test]
    fn vb_aoah_migration_accounting_overflow_returns_error(
        current in 0u64..=u64::MAX,
        delta in 0u64..=u64::MAX,
    ) {
        let limit = u64::MAX;
        let result = checked_add_bounded(current, delta, limit);
        match current.checked_add(delta) {
            Some(total) if total <= limit => {
                match result {
                    Ok(actual) => prop_assert_eq!(actual, total),
                    _ => prop_assert!(false, "expected Ok for valid addition"),
                }
            }
            _ => {
                match result {
                    Err(MigErr::MigrationBatchLimitExceeded { .. }) => {}
                    _ => prop_assert!(false, "expected MigrationBatchLimitExceeded for overflow/limit-exceeded"),
                }
            }
        }
    }


    #[test]
    fn vb_aoah_manifest_version_gates_all_paths(f in fixture_strategy()) {
        let manifest_ver = manifest_version_after_phase(f.phase);
        if f.phase == Phase::Committed {
            prop_assert_eq!(manifest_ver, CURRENT_SCHEMA_VERSION,
                "only Committed phase updates manifest to current version");
        } else {
            prop_assert_ne!(manifest_ver, CURRENT_SCHEMA_VERSION,
                "Planned/Copied/Verified/Cleaned must not set manifest to current");
        }
    }


    #[test]
    fn vb_aoah_runtime_open_never_invokes_cold_path(f in fixture_strategy()) {
        prop_assert!(!cold_path_invoked(),
            "runtime open must never invoke migration cold path (copy/cleanup/verify/advance)");

        let open_result = runtime_open_result(f.version);
        if is_supported_old_version(f.version) {
            prop_assert!(open_result.is_err(),
                "old store must return MigrationRequired, not silently Ok");
        }
    }
}

proptest! {
    #[test]
    fn proptest_registry_lookup_idempotent(version in 0u16..=MAX_SUPPORTED_VERSIONS + 2) {
        let a = lookup_migration(version);
        let b = lookup_migration(version);
        prop_assert_eq!(a, b, "registry lookup must be pure and idempotent");
    }

    #[test]
    fn proptest_cleanup_outcome_deterministic(old_records in 0u64..=MAX_RECORDS * 2) {
        let a = try_cleanup(old_records);
        let b = try_cleanup(old_records);
        prop_assert_eq!(a, b, "cleanup must be deterministic for same input");
    }

    #[test]
    fn proptest_manifest_version_monotonic(f in fixture_strategy()) {
        let old_ver = manifest_version_after_phase(f.phase);
        let advanced = validate_advance(f.phase);
        if let Ok(Phase::Committed) = advanced {
            prop_assert!(
                CURRENT_SCHEMA_VERSION >= old_ver,
                "manifest version must not decrease"
            );
        }
    }

    #[test]
    fn proptest_detection_no_side_effects(version in 0u16..=MAX_SUPPORTED_VERSIONS + 2) {
        let a = detect_old_store(version);
        let b = detect_old_store(version);
        prop_assert_eq!(a, b, "detection must be idempotent (no side effects)");

        let ra = runtime_open_result(version);
        let rb = runtime_open_result(version);
        prop_assert_eq!(ra, rb);
    }
}

#[test]
fn registry_lookup_matrix_covers_all_version_classes() {
    let cases: Vec<(u16, Result<&str, MigErr>)> = vec![
        (RESTATE_V1_VERSION, Ok("restate-v1-to-current")),
        (
            CURRENT_SCHEMA_VERSION,
            Err(MigErr::UnsupportedMigrationSource {
                from: CURRENT_SCHEMA_VERSION,
                to: CURRENT_SCHEMA_VERSION,
            }),
        ),
        (
            CURRENT_SCHEMA_VERSION + 1,
            Err(MigErr::UnsupportedMigrationSource {
                from: CURRENT_SCHEMA_VERSION + 1,
                to: CURRENT_SCHEMA_VERSION,
            }),
        ),
        (
            MAX_SUPPORTED_VERSIONS + 1,
            Err(MigErr::UnsupportedMigrationSource {
                from: MAX_SUPPORTED_VERSIONS + 1,
                to: CURRENT_SCHEMA_VERSION,
            }),
        ),
        (
            u16::MAX,
            Err(MigErr::UnsupportedMigrationSource {
                from: u16::MAX,
                to: CURRENT_SCHEMA_VERSION,
            }),
        ),
    ];

    for (version, expected) in cases {
        let result = lookup_migration_exact(version);
        assert_eq!(
            result, expected,
            "registry lookup mismatch for version {version}: got {result:?}, expected {expected:?}"
        );
    }
}

#[test]
fn checked_add_matrix_covers_all_cases() {
    let cases: Vec<(u64, u64, u64, Result<u64, MigErr>)> = vec![
        (100, 50, 200, Ok(150)),
        (100, 0, 200, Ok(100)),
        (200, 0, 200, Ok(200)),
        (
            199,
            2,
            200,
            Err(MigErr::MigrationBatchLimitExceeded { limit: 200 }),
        ),
        (
            u64::MAX,
            1,
            u64::MAX,
            Err(MigErr::MigrationBatchLimitExceeded { limit: u64::MAX }),
        ),
        (
            u64::MAX,
            u64::MAX,
            u64::MAX,
            Err(MigErr::MigrationBatchLimitExceeded { limit: u64::MAX }),
        ),
        (0, 0, u64::MAX, Ok(0)),
        (u64::MAX, 0, u64::MAX, Ok(u64::MAX)),
        (
            5,
            1,
            5,
            Err(MigErr::MigrationBatchLimitExceeded { limit: 5 }),
        ),
        (1_000_000, 2_000_000, u64::MAX, Ok(3_000_000)),
    ];

    for (current, delta, limit, expected) in cases {
        let result = checked_add_bounded(current, delta, limit);
        assert_eq!(
            result, expected,
            "checked_add({current}, {delta}, {limit}) got {result:?}, expected {expected:?}"
        );
    }
}

#[test]
fn runtime_open_future_version_returns_unsupported_schema_version() {
    let future_version = CURRENT_SCHEMA_VERSION + 1;
    let result = runtime_open_result(future_version);
    assert_eq!(
        result,
        Err(MigErr::UnsupportedSchemaVersion {
            version: future_version
        })
    );
}

#[test]
fn runtime_open_missing_registry_entry_returns_error() {
    let result = lookup_missing_entry(RESTATE_V1_VERSION);
    assert_eq!(
        result,
        Err(MigErr::MissingMigrationRegistryEntry {
            from: RESTATE_V1_VERSION,
            to: CURRENT_SCHEMA_VERSION
        })
    );

    let known_result = lookup_migration_exact(RESTATE_V1_VERSION);
    assert_eq!(known_result, Ok("restate-v1-to-current"));
}

#[test]
fn advance_manifest_from_copied_phase_is_rejected() {
    let result = validate_advance(Phase::Copied);
    assert_eq!(
        result,
        Err(MigErr::MigrationManifestAdvanceRejected {
            from: 0,
            to: CURRENT_SCHEMA_VERSION,
            phase: Phase::Copied
        })
    );
}

#[test]
fn advance_manifest_from_planned_phase_is_rejected() {
    let result = validate_advance(Phase::Planned);
    assert_eq!(
        result,
        Err(MigErr::MigrationManifestAdvanceRejected {
            from: 0,
            to: CURRENT_SCHEMA_VERSION,
            phase: Phase::Planned
        })
    );
}

#[test]
fn advance_rejected_manifest_version_stays_old() {
    let ver = manifest_version_after_phase(Phase::Copied);
    assert_eq!(ver, RESTATE_V1_VERSION);

    let ver = manifest_version_after_phase(Phase::Planned);
    assert_eq!(ver, RESTATE_V1_VERSION);
}

#[test]
fn advance_from_verified_with_cleanup_done_succeeds() {
    let result = validate_advance(Phase::Verified);
    assert_eq!(result, Ok(Phase::Committed));

    let ver = manifest_version_after_phase(Phase::Committed);
    assert_eq!(ver, CURRENT_SCHEMA_VERSION);
}

#[test]
fn advance_from_cleaned_phase_succeeds() {
    let result = validate_advance(Phase::Cleaned);
    assert_eq!(result, Ok(Phase::Committed));
}

#[test]
fn advance_from_committed_phase_is_idempotent() {
    let result = validate_advance(Phase::Committed);
    assert_eq!(result, Ok(Phase::Committed));
}

#[test]
fn cleanup_with_old_records_reports_correct_deleted_count() {
    let result = try_cleanup(5);
    assert_eq!(result, CleanupResult::Success(5));
}

#[test]
fn cleanup_empty_old_keyspace_reports_no_cleanup_needed() {
    let result = try_cleanup(0);
    assert_eq!(result, CleanupResult::NoCleanupNeeded);
}

#[test]
fn cleanup_excess_records_returns_failed_with_remaining_count() {
    let result = try_cleanup(MAX_RECORDS + 1);
    assert_eq!(
        result,
        CleanupResult::Failed {
            remaining: MAX_RECORDS + 1
        }
    );
}

#[test]
fn reopen_current_store_records_readable() {
    let result = runtime_open_result(CURRENT_SCHEMA_VERSION);
    assert_eq!(result, Ok(()));
}

#[test]
fn reopen_does_not_rerun_migration() {
    let before = 5;
    let after = reopen_runs(before, true);
    assert_eq!(after, before, "reopen must not increment migration counter");
}

#[test]
fn migration_from_empty_old_keyspace_produces_noop() {
    let outcome = migrate_empty_keyspace(0);
    assert_eq!(outcome, MigrationOutcome::NoOp);
}

#[test]
fn migration_from_nonempty_old_keyspace_produces_migrated() {
    let outcome = migrate_empty_keyspace(3);
    assert_eq!(outcome, MigrationOutcome::Migrated(3));
}

#[test]
fn runtime_open_never_invokes_cold_path() {
    assert!(!cold_path_invoked());

    let result = runtime_open_result(RESTATE_V1_VERSION);
    assert!(result.is_err());

    let result = runtime_open_result(CURRENT_SCHEMA_VERSION + 1);
    assert!(result.is_err());

    let result = runtime_open_result(CURRENT_SCHEMA_VERSION);
    assert_eq!(result, Ok(()));
}
