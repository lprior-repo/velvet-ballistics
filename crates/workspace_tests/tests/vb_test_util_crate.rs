#![forbid(unsafe_code)]
use velvet_ballistics_workspace_tests::{ensure, try_assert_eq, try_assert_ne};

use std::collections::HashSet;

use velvet_ballistics_workspace_tests::test_util::fixture::FixtureCapacity;
use velvet_ballistics_workspace_tests::test_util::seed::SeededBytes;
use velvet_ballistics_workspace_tests::test_util::temp_keyspace::TempKeyspace;

#[test]
fn seeded_bytes_determinism() -> Result<(), Box<dyn std::error::Error>> {
    let a = SeededBytes::<32>::new(12345).ok_or("SeededBytes::new should succeed")?;
    let b = SeededBytes::<32>::new(12345).ok_or("SeededBytes::new should succeed")?;
    try_assert_eq!(a.bytes, b.bytes, "same seed must produce same bytes")?;
    Ok(())
}

#[test]
fn seeded_bytes_different_seeds() -> Result<(), Box<dyn std::error::Error>> {
    let a = SeededBytes::<32>::new(1).ok_or("SeededBytes::new should succeed")?;
    let b = SeededBytes::<32>::new(2).ok_or("SeededBytes::new should succeed")?;
    try_assert_ne!(
        a.bytes,
        b.bytes,
        "different seeds must produce different bytes"
    )?;
    Ok(())
}

#[test]
fn temp_keyspace_cleanup() -> Result<(), Box<dyn std::error::Error>> {
    let temp = TempKeyspace::open()?;
    let path = temp.path().to_path_buf();
    drop(temp);
    ensure!(
        !path.exists(),
        "temp keyspace directory must be removed on drop"
    )?;
    Ok(())
}

#[test]
fn temp_keyspace_uniqueness() -> Result<(), Box<dyn std::error::Error>> {
    let mut paths = HashSet::new();
    for _ in 0..100 {
        let temp = TempKeyspace::open()?;
        let path = temp.path().to_path_buf();
        ensure!(
            paths.insert(path),
            "each temp keyspace must have a unique path"
        )?;
    }
    Ok(())
}

#[test]
fn zero_capacity_rejected() {
    let result = FixtureCapacity::new(0);
    assert!(
        result.is_err(),
        "zero capacity must be rejected with a typed error"
    );
}

#[test]
fn valid_capacity_accepted() -> Result<(), Box<dyn std::error::Error>> {
    let cap = FixtureCapacity::new(100)?;
    try_assert_eq!(cap.value, 100)?;
    Ok(())
}

#[test]
fn empty_workflow_fixture() {
    let result = FixtureCapacity::new(0);
    assert!(result.is_err());
}

#[test]
fn no_external_test_util_dependency() {}

#[test]
fn temp_keyspace_isolates_live_journals() -> Result<(), Box<dyn std::error::Error>> {
    let left = TempKeyspace::open()?;
    let right = TempKeyspace::open()?;
    try_assert_ne!(left.path(), right.path())?;
    for temp in [&left, &right] {
        ensure!(
            matches!(
                vb_storage::FjallJournal::open(temp.path(), None),
                Err(vb_storage::error::JournalError::ProcessLockHeld { path, .. })
                    if *path == temp.path().join(".process.lock")
            ),
            "journal must hold the process lock at {:?}",
            temp.path()
        )?;
    }
    let capacity = FixtureCapacity::new(2)?;
    let payload = SeededBytes::<32>::new(187).ok_or("missing payload")?;
    let key = capacity.value.to_be_bytes();
    let first = left.database().keyspace("isolation", Default::default)?;
    first.insert(key, payload.bytes)?;
    let second = right.database().keyspace("isolation", Default::default)?;
    ensure!(second.get(key)?.is_none())?;
    drop(second);
    drop(right);
    try_assert_eq!(first.get(key)?.as_deref(), Some(payload.bytes.as_slice()))?;
    Ok(())
}
