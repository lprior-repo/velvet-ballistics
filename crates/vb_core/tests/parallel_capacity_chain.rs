#[macro_use]
#[path = "common/checks.rs"]
mod checks;

use vb_core::{CoreError, InvariantKind, RunFrame, RunId, StepIdx};

#[test]
fn overflow_then_underflow_preserves_room_for_exact_retry() -> Result<(), Box<dyn std::error::Error>>
{
    let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 1, 1)?;
    frame.set_max_parallel_in_flight(u16::MAX);
    frame.add_parallel_in_flight(u16::MAX - 1)?;
    check_assert_eq!(
        frame.add_parallel_in_flight(2),
        Err(CoreError::InternalInvariantViolation {
            reason: InvariantKind::ParallelInFlightOverflow,
        })
    );
    check_assert_eq!(frame.parallel_in_flight(), u16::MAX - 1);
    check_assert_eq!(
        frame.sub_parallel_in_flight(u16::MAX),
        Err(CoreError::InternalInvariantViolation {
            reason: InvariantKind::ParallelInFlightUnderflow,
        })
    );
    check_assert_eq!(frame.parallel_in_flight(), u16::MAX - 1);
    frame.add_parallel_in_flight(1)?;
    check_assert_eq!(frame.parallel_in_flight(), u16::MAX);
    Ok(())
}

#[test]
fn refused_lane_can_retry_after_exact_join() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 1, 1)?;
    frame.set_max_parallel_in_flight(1);
    frame.add_parallel_in_flight(1)?;
    check_assert_eq!(
        frame.add_parallel_in_flight(1),
        Err(CoreError::ParallelLimitExceeded { limit: 1 })
    );
    check_assert_eq!(frame.parallel_in_flight(), 1);
    frame.sub_parallel_in_flight(1)?;
    check_assert_eq!(frame.parallel_in_flight(), 0);
    frame.add_parallel_in_flight(1)?;
    check_assert_eq!(frame.parallel_in_flight(), 1);
    check_assert_eq!(frame.max_parallel_in_flight(), 1);
    Ok(())
}
