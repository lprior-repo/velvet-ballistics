use velvet_ballistics_workspace_tests::try_assert_eq;

use super::support::TestResult;
use vb_core::root_bundle::{OwnedRootBundleError, checked_arena_count, checked_edge_work};

#[test]
fn arena_count_sums_and_overflows() -> TestResult<()> {
    let counts = [0u64, 0, 0, 0];
    let result = checked_arena_count(counts)?;
    try_assert_eq!(result, 0)?;

    let counts = [1u64, 2, 3, 4];
    let result = checked_arena_count(counts)?;
    try_assert_eq!(result, 10)?;

    let counts = [u64::MAX, 0, 0, 0];
    let result = checked_arena_count(counts)?;
    try_assert_eq!(result, u64::MAX)?;

    let counts = [u64::MAX, 1, 0, 0];
    let result = checked_arena_count(counts);
    match result {
        Err(OwnedRootBundleError::ArenaCountOverflow) => {}
        other => {
            return Err(format!("expected ArenaCountOverflow, got {:?}", other).into());
        }
    }

    Ok(())
}

#[test]
fn edge_work_sums_and_exceeds_quota() -> TestResult<()> {
    let result = checked_edge_work(0, 0)?;
    try_assert_eq!(result, 0)?;

    let result = checked_edge_work(999999, 1)?;
    try_assert_eq!(result, 1000000)?;

    let result = checked_edge_work(1000000, 1);
    match result {
        Err(OwnedRootBundleError::GraphEdgeWorkExceeded { edges, limit }) => {
            try_assert_eq!(edges, 1000001)?;
            try_assert_eq!(limit, 1000000)?;
        }
        other => {
            return Err(format!("expected GraphEdgeWorkExceeded, got {:?}", other).into());
        }
    }

    Ok(())
}

#[test]
fn edge_work_overflow_precedes_quota() -> TestResult<()> {
    let result = checked_edge_work(u64::MAX, 1);
    match result {
        Err(OwnedRootBundleError::GraphEdgeWorkOverflow) => {}
        other => {
            return Err(format!("expected GraphEdgeWorkOverflow, got {:?}", other).into());
        }
    }

    Ok(())
}
