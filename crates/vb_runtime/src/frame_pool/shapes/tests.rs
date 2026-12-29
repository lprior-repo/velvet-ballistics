use super::{FramePools, MAX_IDLE_BYTES, MAX_SHAPES};
use crate::frame_pool::{Keep, MAX_IDLE_FRAMES, frame_bytes, on_release};
use crate::test_assertions::TestResult;
use vb_core::errors::CoreResult;
use vb_core::ids::{RunId, StepIdx};

fn use_shape(pools: &mut FramePools, shape: (u16, u16), runs: u64) -> CoreResult<()> {
    let frames = (0..runs)
        .map(|run| pools.take(RunId::new(run), StepIdx::ZERO, shape, 1_024))
        .collect::<CoreResult<Vec<_>>>()?;
    for frame in frames {
        pools.release(frame);
    }
    Ok(())
}

fn idle(pools: &FramePools) -> Vec<((u16, u16), usize)> {
    let entries = pools.pools.iter();
    entries.map(|(shape, pool)| (*shape, pool.idle())).collect()
}

#[test]
fn a_shape_allocates_what_runs_take_and_keeps_few() -> TestResult {
    let mut pools = FramePools::default();
    let frame = pools.take(RunId::new(1), StepIdx::ZERO, (2, 1), 1_024)?;
    check_assert_eq!(pools.idle_bytes(), 0);
    pools.release(frame);
    check_assert_eq!(pools.idle_bytes(), frame_bytes(2, 1));
    use_shape(&mut pools, (2, 1), 100)?;
    check_assert_eq!(idle(&pools), [((2, 1), MAX_IDLE_FRAMES)]);
    check_assert_eq!(pools.get(&(2, 1)).map(|pool| pool.available()), Some(1_024));
    Ok(())
}

#[test]
fn free_frames_of_all_shapes_stay_within_the_shard_bound() -> TestResult {
    let mut pools = FramePools::default();
    for slots in 10_000..10_040 {
        use_shape(&mut pools, (100, slots), 4)?;
        check_condition!(pools.idle_bytes() <= MAX_IDLE_BYTES);
    }
    let kept = idle(&pools);
    check_assert_eq!(kept.last(), Some(&((100, 10_039), 4)));
    check_condition!(kept.len() > 1 && kept.len() < 40, "{kept:?}");
    Ok(())
}

#[test]
fn the_least_recently_used_shape_makes_room() -> TestResult {
    let mut pools = FramePools::default();
    // Six frames of 60,000 slots pass the bound; five do not.
    for slots in [60_000, 60_001, 60_002, 60_003, 60_004] {
        use_shape(&mut pools, (1, slots), 1)?;
    }
    use_shape(&mut pools, (1, 60_000), 1)?;
    use_shape(&mut pools, (1, 60_005), 1)?;
    let kept = [60_002, 60_003, 60_004, 60_000, 60_005].map(|slots| ((1, slots), 1));
    check_assert_eq!(idle(&pools), kept);
    Ok(())
}

#[test]
fn the_number_of_shapes_is_bounded() -> TestResult {
    let mut pools = FramePools::default();
    for slots in 0..200 {
        use_shape(&mut pools, (1, slots), 1)?;
    }
    check_assert_eq!(idle(&pools).len(), MAX_SHAPES);
    Ok(())
}

#[test]
fn more_runs_than_a_pool_can_count_still_get_frames() -> TestResult {
    let mut pools = FramePools::default();
    let runs = 0..5_000;
    let frames = runs
        .map(|run| pools.take(RunId::new(run), StepIdx::ZERO, (1, 1), 5_000))
        .collect::<CoreResult<Vec<_>>>()?;
    for frame in frames {
        pools.release(frame);
    }
    check_assert_eq!(idle(&pools), [((1, 1), MAX_IDLE_FRAMES)]);
    Ok(())
}

#[test]
fn a_released_frame_is_kept_only_within_both_bounds() {
    let limit = 100;
    let cases = [
        (0, 0, 100, Keep::Store),
        (0, 0, 101, Keep::Drop),
        (0, 60, 40, Keep::Store),
        (0, 61, 40, Keep::MakeRoom),
        (3, 0, 1, Keep::Store),
        (4, 0, 1, Keep::Drop),
        (0, u64::MAX, 1, Keep::MakeRoom),
    ];
    for (idle, pooled, frame, expected) in cases {
        assert_eq!(on_release(idle, 4, pooled, frame, limit), expected);
    }
}

#[test]
fn oversized_shard_spills_after_exact_pool_boundary() -> TestResult {
    let mut pools = FramePools::default();
    let shape = (1, 0);
    let held = (0..4_096)
        .map(|run| pools.take(RunId::new(run), StepIdx::ZERO, shape, 4_097))
        .collect::<CoreResult<Vec<_>>>()?;
    let pool = pools.get(&shape).map(|p| (p.capacity(), p.available()));
    check_assert_eq!(pool, Some((4_096, 0)));
    let extra = pools.take(RunId::new(4_096), StepIdx::ZERO, shape, 4_097)?;
    check_assert_eq!(extra.run_id(), RunId::new(4_096));
    check_assert_eq!(pools.get(&shape).map(|p| p.available()), Some(0));
    for frame in held.into_iter().chain([extra]) {
        pools.release(frame);
    }
    let pool = pools.get(&shape).map(|p| (p.available(), p.idle()));
    check_assert_eq!(pool, Some((4_096, MAX_IDLE_FRAMES)));
    Ok(())
}

#[test]
fn fresh_and_idle_refusals_preserve_permits() -> TestResult {
    use vb_core::CoreError;
    let mut pool = super::FramePool::new(1, 0, 1)?;
    let run = RunId::new(1);
    let step = StepIdx::new(1);
    for idle in [0, 1] {
        check_assert_eq!(
            pool.take(run, step).err(),
            Some(CoreError::InvalidProgramCounter { step })
        );
        check_assert_eq!((pool.available(), pool.idle()), (1, idle));
        let frame = pool.take(run, StepIdx::ZERO)?;
        check_assert_eq!(
            pool.take(run, StepIdx::ZERO).err(),
            Some(CoreError::AllocationFailed)
        );
        check_assert_eq!((pool.available(), pool.idle()), (0, 0));
        pool.release(frame);
    }
    Ok(())
}

#[test]
fn idle_storage_reservation_failure_is_not_a_shape_error() {
    let failure = crate::frame_pool::idle_storage(usize::MAX).err();
    assert_eq!(failure, Some(vb_core::CoreError::AllocationFailed));
}
