use super::*;
use crate::ids::StepIdx;

fn make_group(owner: u16) -> crate::test_assertions::LaneTestResult<GroupId> {
    Ok(GroupId::new(StepIdx::new(owner), 1)?)
}

fn make_pool(cap: u16, total: u32) -> crate::test_assertions::LaneTestResult<LanePool> {
    Ok(LanePool::new(&make_group(0)?, total, cap, 100, 10)?)
}

#[test]
fn admit_releases_cycle() -> crate::test_assertions::LaneTestResult {
    let mut pool = make_pool(2, 3)?;

    let t0 = pool.admit()?;
    check_assert_eq!(t0.item_ordinal(), 0);

    let t1 = pool.admit()?;
    check_assert_eq!(t1.item_ordinal(), 1);

    check_assert_eq!(pool.admit(), Err(LaneError::Full));

    pool.release(t0)?;
    check_assert_eq!(pool.live_count(), 1);

    let t2 = pool.admit()?;
    check_assert_eq!(t2.item_ordinal(), 2);
    check_assert_eq!(t2.physical_slot(), t0.physical_slot());
    check_assert_eq!(
        t2.lease_generation(),
        t0.lease_generation()
            .checked_add(1)
            .ok_or_else(|| String::from("lease generation overflow"))?
    );
    Ok(())
}

#[test]
fn stale_token_rejected() -> crate::test_assertions::LaneTestResult {
    let mut pool = make_pool(1, 2)?;

    let t0 = pool.admit()?;
    pool.release(t0)?;

    let t1 = pool.admit()?;

    check_assert_eq!(pool.release(t0), Err(LaneError::Stale));

    pool.release(t1)?;
    Ok(())
}

#[test]
fn foreign_group_rejected() -> crate::test_assertions::LaneTestResult {
    let group1 = make_group(0)?;
    let group2 = make_group(1)?;

    let mut pool1 = LanePool::new(&group1, 1, 1, 100, 10)?;
    let t = pool1.admit()?;

    let mut pool2 = LanePool::new(&group2, 1, 1, 100, 10)?;
    check_assert_eq!(pool2.release(t), Err(LaneError::Foreign));
    Ok(())
}

#[test]
fn duplicate_release_rejected() -> crate::test_assertions::LaneTestResult {
    let mut pool = make_pool(2, 2)?;
    let t0 = pool.admit()?;
    pool.release(t0)?;
    check_assert_eq!(pool.release(t0), Err(LaneError::DuplicateRelease));
    Ok(())
}

#[test]
fn policy_validation() -> crate::test_assertions::LaneTestResult {
    let group = make_group(0)?;

    check_assert_eq!(
        LanePool::new(&group, 10, 0, 100, 10),
        Err(LaneError::ZeroCapacity)
    );

    check_assert_eq!(
        LanePool::new(&group, 10, 20, 100, 10),
        Err(LaneError::CapacityOverPolicy)
    );

    check_assert_eq!(
        LanePool::new(&group, 200, 5, 100, 10),
        Err(LaneError::TotalOverPolicy)
    );
    Ok(())
}

#[test]
fn empty_total_exhausted() -> crate::test_assertions::LaneTestResult {
    let mut pool = make_pool(2, 0)?;
    check_assert_eq!(pool.admit(), Err(LaneError::Exhausted));
    Ok(())
}

#[test]
fn generation_overflow() -> crate::test_assertions::LaneTestResult {
    let group = make_group(0)?;
    let mut pool = LanePool::new(&group, 10, 1, 100, 10)?;

    let t = pool.admit()?;
    pool.release(t)?;

    pool.slots
        .first_mut()
        .ok_or_else(|| String::from("empty lane pool"))?
        .generation = u64::MAX;

    let before = pool.clone();
    check_assert_eq!(pool.admit(), Err(LaneError::GenerationOverflow));
    check_assert_eq!(pool, before);
    Ok(())
}

#[test]
fn total_exceeds_u16() -> crate::test_assertions::LaneTestResult {
    let group = make_group(0)?;
    let pool = LanePool::new(&group, 100000, 2, 100000, 10)?;
    check_assert_eq!(pool.slots.len(), 2);
    Ok(())
}

#[test]
fn round_robin_cursor() -> crate::test_assertions::LaneTestResult {
    let mut pool = make_pool(3, 6)?;

    let t0 = pool.admit()?;
    let t1 = pool.admit()?;
    let t2 = pool.admit()?;

    check_assert_eq!(pool.admit(), Err(LaneError::Full));

    pool.release(t0)?;
    pool.release(t1)?;
    pool.release(t2)?;

    let t3 = pool.admit()?;
    check_assert_eq!(t3.physical_slot(), 0);
    Ok(())
}

#[test]
fn zero_group_generation() {
    assert_eq!(
        GroupId::new(StepIdx::new(0), 0),
        Err(LaneError::InvalidGeneration)
    );
}

#[test]
fn cursor_follows_selected_slot_after_skipping_busy_lanes() -> crate::test_assertions::LaneTestResult
{
    let mut pool = make_pool(3, 8)?;
    let first = pool.admit()?;
    let second = pool.admit()?;
    let third = pool.admit()?;
    pool.release(second)?;
    let reused = pool.admit()?;
    check_assert_eq!(reused.physical_slot(), second.physical_slot());
    pool.release(third)?;
    pool.release(reused)?;
    let next = pool.admit()?;
    check_assert_eq!(next.physical_slot(), third.physical_slot());
    pool.release(first)?;
    Ok(())
}

#[test]
fn rejected_operations_preserve_all_lease_state() -> crate::test_assertions::LaneTestResult {
    let mut pool = make_pool(1, 3)?;
    let first = pool.admit()?;
    let before = pool.clone();
    check_assert_eq!(pool.admit(), Err(LaneError::Full));
    check_assert_eq!(pool, before);
    let mut other = LanePool::new(&make_group(1)?, 1, 1, 100, 10)?;
    let foreign = other.admit()?;
    check_assert_eq!(pool.release(foreign), Err(LaneError::Foreign));
    check_assert_eq!(pool, before);
    pool.release(first)?;
    let released = pool.clone();
    check_assert_eq!(pool.release(first), Err(LaneError::DuplicateRelease));
    check_assert_eq!(pool, released);
    let current = pool.admit()?;
    let before = pool.clone();
    check_assert_eq!(pool.release(first), Err(LaneError::Stale));
    check_assert_eq!(pool, before);
    pool.release(current)?;
    let last = pool.admit()?;
    let before = pool.clone();
    check_assert_eq!(pool.admit(), Err(LaneError::Exhausted));
    check_assert_eq!(pool, before);
    pool.release(last)?;
    Ok(())
}
