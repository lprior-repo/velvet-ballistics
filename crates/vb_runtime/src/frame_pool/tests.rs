use super::{FramePool, MAX_POOL_CAPACITY};
use vb_core::frame::RunFrame;
use vb_core::ids::{RunId, SlotIdx, StepIdx};

fn new_pool(step_count: u16, slot_count: u16, capacity: usize) -> FramePool {
    let result = FramePool::new(step_count, slot_count, capacity);
    assert_eq!(result.as_ref().map(|_| ()), Ok(()));
    match result {
        Ok(pool) => pool,
        Err(_) => unreachable!("asserted Ok above"),
    }
}

#[test]
fn pool_creates_with_valid_capacity() {
    assert_eq!(FramePool::new(10, 5, 16).as_ref().map(|_| ()), Ok(()));
}

#[test]
fn pool_rejects_zero_capacity() {
    let result = FramePool::new(10, 5, 0);
    assert_eq!(
        result.as_ref().map(|_| ()),
        Err(&vb_core::errors::CoreError::ResourceLimitExceeded {
            resource: "frame_pool_capacity",
        })
    );
}

#[test]
fn pool_rejects_excessive_capacity() {
    let result = FramePool::new(10, 5, MAX_POOL_CAPACITY + 1);
    assert_eq!(
        result.as_ref().map(|_| ()),
        Err(&vb_core::errors::CoreError::ResourceLimitExceeded {
            resource: "frame_pool_capacity",
        })
    );
}

#[test]
fn take_returns_preallocated_frame() {
    let mut pool = new_pool(2, 1, 4);
    let frame = pool.take(RunId::new(1), StepIdx::new(0));
    assert_eq!(frame.map(|f| f.run_id()), Ok(RunId::new(1)));
}

#[test]
fn release_and_reuse_frame() -> Result<(), String> {
    let mut pool = new_pool(2, 1, 4);
    let frame = pool.take(RunId::new(1), StepIdx::new(0));
    check_assert_eq!(frame.as_ref().map(|f| f.run_id()), Ok(RunId::new(1)));
    let frame = match frame {
        Ok(f) => f,
        Err(error) => return Err(format!("setup: {error:?}")),
    };
    pool.release(frame);
    check_assert_eq!(pool.available(), 4);

    let reused = pool.take(RunId::new(2), StepIdx::new(0));
    check_assert_eq!(reused.map(|f| f.run_id()), Ok(RunId::new(2)));
    Ok(())
}

#[test]
fn release_drops_when_at_capacity() -> Result<(), String> {
    let mut pool = new_pool(2, 1, 1);
    let frame1 = pool.take(RunId::new(1), StepIdx::new(0));
    check_assert_eq!(frame1.as_ref().map(|f| f.run_id()), Ok(RunId::new(1)));
    let frame2 = pool.take(RunId::new(2), StepIdx::new(0));
    check_condition!(matches!(
        frame2,
        Err(vb_core::errors::CoreError::AllocationFailed)
    ));
    let frame1 = match frame1 {
        Ok(f) => f,
        Err(error) => return Err(format!("setup: {error:?}")),
    };
    pool.release(frame1);
    check_assert_eq!(pool.available(), 1);
    Ok(())
}

#[test]
fn is_empty_returns_false_for_new_pool() {
    let pool = new_pool(2, 1, 4);
    assert_eq!(
        pool.is_empty(),
        false,
        "pool is pre-allocated with capacity frames"
    );
    assert_eq!(pool.available(), 4);
}

#[test]
fn is_empty_returns_true_after_taking_all() -> Result<(), String> {
    let mut pool = new_pool(2, 1, 4);
    check_assert_eq!(pool.is_empty(), false);
    for i in 1u64..=4 {
        let frame = match pool.take(RunId::new(i), StepIdx::new(0)) {
            Ok(f) => f,
            Err(error) => return Err(format!("setup: {error:?}")),
        };
        drop(frame);
    }
    check_assert_eq!(pool.is_empty(), true);
    Ok(())
}

#[test]
fn capacity_returns_configured_value() {
    let pool = new_pool(10, 5, 42);
    assert_eq!(pool.capacity(), 42);
    assert_eq!(pool.available(), 42, "pool is pre-allocated");
}

#[test]
fn frame_pool_new_preallocates_capacity_frames() {
    let pool = new_pool(2, 1, 8);
    assert_eq!(pool.capacity(), 8);
    assert_eq!(
        pool.available(),
        8,
        "all 8 frames pre-allocated at construction"
    );
    assert_eq!(pool.is_empty(), false);
}

#[test]
fn frame_pool_no_runtime_allocation_after_construction() {
    let mut pool = new_pool(2, 1, 4);
    let storage = pool.frames.as_ptr();
    for i in 1u64..=100 {
        let run = RunId::new(i);
        assert_eq!(recycle_frame(&mut pool, run), Ok(run));
        assert_eq!(pool.frames.as_ptr(), storage);
        assert_eq!(pool.available(), 4);
    }
}

fn recycle_frame(pool: &mut FramePool, run: RunId) -> vb_core::errors::CoreResult<RunId> {
    let frame = pool.take(run, StepIdx::new(0))?;
    let acquired = frame.run_id();
    pool.release(frame);
    Ok(acquired)
}

#[test]
fn frame_pool_exhausted_take_returns_error() -> proptest::test_runner::TestCaseResult {
    let mut pool = new_pool(2, 1, 2);
    let _f1 = pool.take(RunId::new(1), StepIdx::new(0))?;
    let _f2 = pool.take(RunId::new(2), StepIdx::new(0))?;
    let result = pool.take(RunId::new(3), StepIdx::new(0));
    proptest::prop_assert!(matches!(
        result,
        Err(vb_core::errors::CoreError::AllocationFailed)
    ));
    Ok(())
}

#[test]
fn frame_pool_new_creates_pool_with_capacity() {
    let pool = new_pool(2, 1, 8);
    assert_eq!(pool.capacity(), 8);
    assert_eq!(pool.available(), 8);
}

#[test]
fn frame_pool_acquire_returns_frame_when_available() {
    let mut pool = new_pool(2, 1, 4);
    let result = pool.take(RunId::new(1), StepIdx::new(0));
    assert_eq!(result.as_ref().map(|f| f.run_id()), Ok(RunId::new(1)));
}

#[test]
fn frame_pool_release_returns_frame_to_pool() -> Result<(), String> {
    let mut pool = new_pool(2, 1, 4);
    let frame = pool.take(RunId::new(1), StepIdx::new(0));
    check_assert_eq!(frame.as_ref().map(|f| f.run_id()), Ok(RunId::new(1)));
    let frame = match frame {
        Ok(f) => f,
        Err(error) => return Err(format!("setup: {error:?}")),
    };
    pool.release(frame);
    check_assert_eq!(pool.available(), 4);
    let reused = pool.take(RunId::new(2), StepIdx::new(0));
    check_assert_eq!(reused.is_ok(), true);
    Ok(())
}

#[test]
fn frame_pool_is_empty_when_all_acquired() -> Result<(), String> {
    let mut pool = new_pool(2, 1, 1);
    let frame = pool.take(RunId::new(1), StepIdx::new(0));
    check_assert_eq!(pool.is_empty(), true);
    let frame = match frame {
        Ok(f) => f,
        Err(error) => return Err(format!("setup: {error:?}")),
    };
    pool.release(frame);
    check_assert_eq!(pool.is_empty(), false);
    Ok(())
}

#[test]
fn frame_pool_is_not_empty_after_release() -> Result<(), String> {
    let mut pool = new_pool(2, 1, 4);
    let frame = match pool.take(RunId::new(1), StepIdx::new(0)) {
        Ok(f) => f,
        Err(error) => return Err(format!("setup: {error:?}")),
    };
    pool.release(frame);
    check_assert_eq!(pool.is_empty(), false);
    check_assert_eq!(pool.available(), 4);
    Ok(())
}

#[test]
fn frame_pool_release_then_acquire_yields_recycled_frame() -> Result<(), String> {
    let mut pool = new_pool(2, 1, 4);
    let frame = match pool.take(RunId::new(1), StepIdx::new(0)) {
        Ok(f) => f,
        Err(error) => return Err(format!("setup: {error:?}")),
    };
    pool.release(frame);
    let recycled = pool.take(RunId::new(2), StepIdx::new(0));
    match recycled {
        Ok(f) => {
            check_assert_eq!(f.run_id(), RunId::new(2));
        }
        Err(error) => return Err(format!("reacquire: {error:?}")),
    }
    Ok(())
}

#[test]
fn frame_pool_rejects_exactly_max_plus_one_capacity() {
    let result = FramePool::new(2, 1, MAX_POOL_CAPACITY + 1);
    assert_eq!(
        result.as_ref().map(|_| ()),
        Err(&vb_core::errors::CoreError::ResourceLimitExceeded {
            resource: "frame_pool_capacity",
        })
    );
}

#[test]
fn frame_pool_accepts_max_capacity() {
    let result = FramePool::new(2, 1, MAX_POOL_CAPACITY);
    assert_eq!(result.as_ref().map(|_| ()), Ok(()));
}

#[test]
fn frame_pool_multiple_release_and_take_cycle() -> Result<(), String> {
    let mut pool = new_pool(2, 1, 4);
    let f1 = match pool.take(RunId::new(1), StepIdx::new(0)) {
        Ok(f) => f,
        Err(error) => return Err(format!("setup: {error:?}")),
    };
    let f2 = match pool.take(RunId::new(2), StepIdx::new(0)) {
        Ok(f) => f,
        Err(error) => return Err(format!("setup: {error:?}")),
    };
    pool.release(f1);
    pool.release(f2);
    check_assert_eq!(pool.available(), 4);
    let recycled = pool.take(RunId::new(3), StepIdx::new(0));
    check_assert_eq!(recycled.is_ok(), true);
    check_assert_eq!(pool.available(), 3);
    Ok(())
}

#[test]
fn frame_pool_new_with_different_step_counts() {
    let mut pool_1 = new_pool(1, 1, 4);
    let mut pool_10 = new_pool(10, 1, 4);
    let mut pool_100 = new_pool(100, 1, 4);
    let r1 = pool_1.take(RunId::new(1), StepIdx::new(0));
    let r10 = pool_10.take(RunId::new(2), StepIdx::new(0));
    let r100 = pool_100.take(RunId::new(3), StepIdx::new(0));
    assert_eq!(r1.is_ok(), true);
    assert_eq!(r10.is_ok(), true);
    assert_eq!(r100.is_ok(), true);
}

#[test]
fn frame_pool_new_with_different_slot_counts() {
    let mut pool_1 = new_pool(2, 1, 4);
    let mut pool_8 = new_pool(2, 8, 4);
    let r1 = pool_1.take(RunId::new(1), StepIdx::new(0));
    let r8 = pool_8.take(RunId::new(2), StepIdx::new(0));
    assert_eq!(r1.is_ok(), true);
    assert_eq!(r8.is_ok(), true);
}

#[test]
fn frame_pool_take_returns_preallocated_frame_when_no_recycled() {
    let mut pool = new_pool(2, 1, 4);
    assert_eq!(pool.available(), 4);
    let frame = pool.take(RunId::new(42), StepIdx::new(0));
    match frame {
        Ok(f) => {
            assert_eq!(f.run_id(), RunId::new(42));
        }
        Err(_) => {
            assert!(false);
        }
    }
}

#[test]
fn frame_pool_take_with_nonzero_first_step() {
    let mut pool = new_pool(4, 1, 4);
    let frame = pool.take(RunId::new(1), StepIdx::new(2));
    match frame {
        Ok(f) => {
            assert_eq!(f.pc(), StepIdx::new(2));
        }
        Err(_) => {
            assert!(false);
        }
    }
}

#[test]
fn frame_pool_release_at_capacity_drops_frame() -> Result<(), String> {
    let mut pool = new_pool(2, 1, 2);
    let f1 = match pool.take(RunId::new(1), StepIdx::new(0)) {
        Ok(f) => f,
        Err(error) => return Err(format!("setup: {error:?}")),
    };
    let f2 = match pool.take(RunId::new(2), StepIdx::new(0)) {
        Ok(f) => f,
        Err(error) => return Err(format!("setup: {error:?}")),
    };
    pool.release(f1);
    pool.release(f2);
    check_assert_eq!(pool.available(), 2);
    let f3 = match pool.take(RunId::new(3), StepIdx::new(0)) {
        Ok(f) => f,
        Err(error) => return Err(format!("setup: {error:?}")),
    };
    pool.release(f3);
    check_assert_eq!(pool.available(), 2);
    Ok(())
}

#[test]
fn frame_pool_capacity_one_works() -> Result<(), String> {
    let mut pool = new_pool(2, 1, 1);
    let frame = match pool.take(RunId::new(1), StepIdx::new(0)) {
        Ok(f) => f,
        Err(error) => return Err(format!("setup: {error:?}")),
    };
    pool.release(frame);
    check_assert_eq!(pool.available(), 1);
    check_assert_eq!(pool.is_empty(), false);
    let again = pool.take(RunId::new(2), StepIdx::new(0));
    check_assert_eq!(again.is_ok(), true);
    check_assert_eq!(pool.available(), 0);
    Ok(())
}

#[test]
fn frame_pool_reused_frame_gets_new_pc() -> Result<(), String> {
    let mut pool = new_pool(4, 1, 4);
    let frame = match pool.take(RunId::new(1), StepIdx::new(0)) {
        Ok(f) => f,
        Err(error) => return Err(format!("setup: {error:?}")),
    };
    pool.release(frame);
    let reused = pool.take(RunId::new(2), StepIdx::new(3));
    match reused {
        Ok(f) => {
            check_assert_eq!(f.pc(), StepIdx::new(3));
        }
        Err(error) => return Err(format!("reacquire: {error:?}")),
    }
    Ok(())
}

#[test]
fn frame_pool_reused_frame_clears_prior_state() -> Result<(), String> {
    let mut pool = new_pool(4, 2, 4);
    let mut frame = match pool.take(RunId::new(1), StepIdx::new(0)) {
        Ok(f) => f,
        Err(error) => return Err(format!("setup: {error:?}")),
    };
    check_assert_eq!(frame.mark_succeeded(StepIdx::new(1)), Ok(()));
    check_assert_eq!(
        frame.write_slot(SlotIdx::ZERO, vb_core::SlotValue::Bool(true)),
        Ok(())
    );
    check_assert_eq!(
        frame.write_taint(SlotIdx::ZERO, vb_core::Taint::Secret),
        Ok(())
    );
    check_assert_eq!(frame.increment_executed(), Ok(()));
    pool.release(frame);

    let reused = match pool.take(RunId::new(2), StepIdx::new(3)) {
        Ok(f) => f,
        Err(error) => return Err(format!("setup: {error:?}")),
    };

    check_assert_eq!(reused.run_id(), RunId::new(2));
    check_assert_eq!(reused.pc(), StepIdx::new(3));
    check_assert_eq!(reused.executed(), 0);
    check_assert_eq!(
        reused.step_state(StepIdx::new(1)),
        Ok(vb_core::StepState::Pending)
    );
    check_assert_eq!(
        reused.read_slot(SlotIdx::ZERO),
        Err(vb_core::CoreError::SlotUninitialized {
            slot: SlotIdx::ZERO
        })
    );
    check_assert_eq!(
        reused.read_taint(SlotIdx::ZERO),
        Err(vb_core::CoreError::SlotUninitialized {
            slot: SlotIdx::ZERO
        })
    );
    Ok(())
}

#[test]
fn frame_pool_available_starts_at_capacity() {
    let pool = new_pool(2, 1, 4);
    assert_eq!(pool.available(), 4);
}

#[test]
fn frame_pool_capacity_is_const() {
    let pool = new_pool(2, 1, 16);
    assert_eq!(pool.capacity(), 16);
}

#[test]
fn frame_pool_exhausted_take_returns_error_no_fresh_alloc() {
    let mut pool = new_pool(2, 1, 2);
    let f1 = pool.take(RunId::new(1), StepIdx::new(0));
    let f2 = pool.take(RunId::new(2), StepIdx::new(0));
    assert!(f1.is_ok());
    assert!(f2.is_ok());
    let f3 = pool.take(RunId::new(3), StepIdx::new(0));
    assert!(matches!(
        f3,
        Err(vb_core::errors::CoreError::AllocationFailed)
    ));
}

#[test]
fn frame_pool_release_wrong_dimension_frame_is_silently_dropped() -> Result<(), String> {
    let mut pool_a = new_pool(2, 1, 4);
    check_assert_eq!(pool_a.available(), 4);
    let mut pool_b = new_pool(4, 2, 4);
    check_assert_eq!(pool_b.available(), 4);
    let frame = match pool_b.take(RunId::new(1), StepIdx::new(0)) {
        Ok(f) => f,
        Err(error) => return Err(format!("setup: {error:?}")),
    };
    check_assert_eq!(pool_a.available(), 4);
    pool_a.release(frame);
    check_assert_eq!(pool_a.available(), 4);
    check_assert_eq!(pool_b.available(), 3);
    Ok(())
}

#[test]
fn frame_pool_release_never_panics_or_overflows_capacity() -> Result<(), String> {
    let mut pool = new_pool(2, 1, 1);
    for i in 1u64..=5 {
        let frame = match pool.take(RunId::new(i), StepIdx::new(0)) {
            Ok(f) => f,
            Err(error) => return Err(format!("setup: {error:?}")),
        };
        pool.release(frame);
    }
    check_assert_eq!(pool.available(), 1);
    Ok(())
}

#[test]
fn frame_pool_zero_step_count_rejects_construction() -> proptest::test_runner::TestCaseResult {
    let result = FramePool::new(0, 1, 4);
    match result {
        Err(vb_core::errors::CoreError::InvalidCompiledWorkflow { reason }) => {
            proptest::prop_assert_eq!(reason, "step_count_zero");
        }
        Err(other) => {
            let msg = format!("unexpected error: {other:?}");
            return Err(proptest::test_runner::TestCaseError::fail(msg));
        }
        Ok(_) => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "expected error for step_count=0",
            ));
        }
    }
    Ok(())
}

#[test]
fn frame_pool_reused_frame_has_clean_taint_state() -> Result<(), String> {
    let mut pool = new_pool(4, 2, 4);
    let mut frame = match pool.take(RunId::new(1), StepIdx::new(0)) {
        Ok(f) => f,
        Err(error) => return Err(format!("setup: {error:?}")),
    };
    check_assert_eq!(
        frame.write_slot(SlotIdx::ZERO, vb_core::SlotValue::I64(42)),
        Ok(())
    );
    check_assert_eq!(
        frame.write_taint(SlotIdx::ZERO, vb_core::Taint::Secret),
        Ok(())
    );
    pool.release(frame);
    let reused = match pool.take(RunId::new(2), StepIdx::new(0)) {
        Ok(f) => f,
        Err(error) => return Err(format!("setup: {error:?}")),
    };
    check_assert_eq!(
        reused.read_taint(SlotIdx::ZERO),
        Err(vb_core::CoreError::SlotUninitialized {
            slot: SlotIdx::ZERO
        })
    );
    Ok(())
}

#[test]
fn frame_pool_take_release_take_preserves_pool_consistency_under_rapid_cycle() -> Result<(), String>
{
    let mut pool = new_pool(2, 1, 1);
    for i in 1u64..=10 {
        let frame = match pool.take(RunId::new(i), StepIdx::new(0)) {
            Ok(f) => f,
            Err(error) => return Err(format!("setup: {error:?}")),
        };
        pool.release(frame);
    }
    check_assert_eq!(pool.available(), 1);
    let reused = pool.take(RunId::new(99), StepIdx::new(0));
    match reused {
        Ok(f) => {
            check_assert_eq!(f.run_id(), RunId::new(99));
            check_assert_eq!(f.pc(), StepIdx::new(0));
        }
        Err(error) => return Err(format!("reacquire: {error:?}")),
    }
    Ok(())
}

#[test]
fn frame_pool_release_after_release_at_capacity_drops_all_extras() {
    let mut pool = new_pool(2, 1, 2);
    let frames: Vec<RunFrame> = (1..=2u64)
        .filter_map(|i| pool.take(RunId::new(i), StepIdx::new(0)).ok())
        .collect();
    assert_eq!(frames.len(), 2);
    for frame in frames {
        pool.release(frame);
    }
    assert_eq!(pool.available(), 2);
    assert_eq!(pool.capacity(), 2);
}

#[test]
fn frame_pool_zero_slot_count_allocates_successfully() {
    let mut pool = new_pool(2, 0, 4);
    let result = pool.take(RunId::new(1), StepIdx::new(0));
    assert_eq!(result.as_ref().map(|f| f.run_id()), Ok(RunId::new(1)));
}

#[test]
fn frame_pool_large_capacity_at_boundary_succeeds() -> Result<(), String> {
    let result = FramePool::new(2, 1, 4096);
    check_assert_eq!(result.as_ref().map(|_| ()), Ok(()));
    let pool = match result {
        Ok(p) => p,
        Err(error) => return Err(format!("setup: {error:?}")),
    };
    check_assert_eq!(pool.capacity(), 4096);
    check_assert_eq!(pool.available(), 4096, "all frames pre-allocated");
    Ok(())
}

#[test]
fn frame_pool_reused_frame_step_count_matches_pool_config() -> Result<(), String> {
    let mut pool = new_pool(8, 2, 4);
    let frame = match pool.take(RunId::new(1), StepIdx::new(0)) {
        Ok(f) => f,
        Err(error) => return Err(format!("setup: {error:?}")),
    };
    check_assert_eq!(frame.step_count(), 8);
    pool.release(frame);
    let reused = match pool.take(RunId::new(2), StepIdx::new(0)) {
        Ok(f) => f,
        Err(error) => return Err(format!("setup: {error:?}")),
    };
    check_assert_eq!(reused.step_count(), 8);
    check_assert_eq!(reused.slot_count(), 2);
    Ok(())
}

#[test]
fn frame_pool_concurrent_dimension_pools_do_not_interfere() -> Result<(), String> {
    let mut pool_a = new_pool(2, 1, 4);
    let mut pool_b = new_pool(4, 2, 4);
    check_assert_eq!(pool_a.available(), 4);
    check_assert_eq!(pool_b.available(), 4);
    let frame_b = match pool_b.take(RunId::new(1), StepIdx::new(0)) {
        Ok(f) => f,
        Err(error) => return Err(format!("setup: {error:?}")),
    };
    pool_a.release(frame_b);
    check_assert_eq!(pool_a.available(), 4);
    check_assert_eq!(pool_b.available(), 3);
    let frame_a = match pool_a.take(RunId::new(2), StepIdx::new(0)) {
        Ok(f) => f,
        Err(error) => return Err(format!("setup: {error:?}")),
    };
    pool_a.release(frame_a);
    check_assert_eq!(pool_a.available(), 4);
    Ok(())
}

#[test]
fn frame_pool_take_returns_error_when_exhausted() {
    let mut pool = new_pool(4, 2, 1);
    let frame = pool.take(RunId::new(1), StepIdx::new(0));
    assert!(frame.is_ok());
    let second = pool.take(RunId::new(2), StepIdx::new(0));
    assert!(matches!(
        second,
        Err(vb_core::errors::CoreError::AllocationFailed)
    ));
}

#[test]
fn frame_pool_reused_frame_has_zero_executed_count() -> Result<(), String> {
    let mut pool = new_pool(4, 2, 4);
    let mut frame = match pool.take(RunId::new(1), StepIdx::new(0)) {
        Ok(f) => f,
        Err(error) => return Err(format!("setup: {error:?}")),
    };
    for _ in 0..10 {
        check_assert_eq!(frame.increment_executed(), Ok(()));
    }
    check_assert_eq!(frame.executed(), 10);
    pool.release(frame);

    let reused = match pool.take(RunId::new(2), StepIdx::new(0)) {
        Ok(f) => f,
        Err(error) => return Err(format!("setup: {error:?}")),
    };
    check_assert_eq!(
        reused.executed(),
        0,
        "reused frame must have clean executed counter"
    );
    Ok(())
}

#[test]
fn frame_pool_capacity_one_never_exceeds_limit() -> Result<(), String> {
    let mut pool = new_pool(2, 1, 1);
    for i in 1u64..=100 {
        let frame = match pool.take(RunId::new(i), StepIdx::new(0)) {
            Ok(f) => f,
            Err(error) => return Err(format!("setup: {error:?}")),
        };
        pool.release(frame);
    }
    check_assert_eq!(pool.available(), 1);
    check_assert_eq!(pool.capacity(), 1);
    Ok(())
}
