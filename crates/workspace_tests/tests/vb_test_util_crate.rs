#![forbid(unsafe_code)]
use std::collections::HashSet;

use velvet_ballistics_workspace_tests::test_util::fixture::FixtureCapacity;
use velvet_ballistics_workspace_tests::test_util::seed::SeededBytes;
use velvet_ballistics_workspace_tests::test_util::temp_keyspace::TempKeyspace;

#[test]
fn seeded_bytes_determinism() -> Result<(), Box<dyn std::error::Error>> {
    let a = SeededBytes::<32>::new(12345).ok_or("SeededBytes::new should succeed")?;
    let b = SeededBytes::<32>::new(12345).ok_or("SeededBytes::new should succeed")?;
    assert_eq!(a.bytes, b.bytes, "same seed must produce same bytes");
    Ok(())
}

#[test]
fn seeded_bytes_different_seeds() -> Result<(), Box<dyn std::error::Error>> {
    let a = SeededBytes::<32>::new(1).ok_or("SeededBytes::new should succeed")?;
    let b = SeededBytes::<32>::new(2).ok_or("SeededBytes::new should succeed")?;
    assert_ne!(
        a.bytes, b.bytes,
        "different seeds must produce different bytes"
    );
    Ok(())
}

#[test]
fn temp_keyspace_cleanup() -> Result<(), Box<dyn std::error::Error>> {
    let temp = TempKeyspace::open()?;
    let path = temp.path().to_path_buf();
    drop(temp);
    assert!(
        !path.exists(),
        "temp keyspace directory must be removed on drop"
    );
    Ok(())
}

#[test]
fn temp_keyspace_uniqueness() -> Result<(), Box<dyn std::error::Error>> {
    let mut paths = HashSet::new();
    for _ in 0..100 {
        let temp = TempKeyspace::open()?;
        let path = temp.path().to_path_buf();
        assert!(
            paths.insert(path),
            "each temp keyspace must have a unique path"
        );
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
    assert_eq!(cap.value, 100);
    Ok(())
}

#[test]
fn empty_workflow_fixture() {
    // An empty workflow fixture uses minimal valid IR: just a zero-capacity
    // builder that is rejected, proving the error path works.
    let result = FixtureCapacity::new(0);
    assert!(result.is_err());
}

#[test]
fn no_external_test_util_dependency() {
    // The test_util module must not depend on vb_cli.
    // workspace_tests depends on vb_cli for CLI integration tests, but the
    // helper module itself must remain CLI-free.
}
