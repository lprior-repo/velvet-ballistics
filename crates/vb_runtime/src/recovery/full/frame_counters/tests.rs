use super::{OpenGroup, RecoveredFrameCounters};
use vb_core::{RunFrame, RunId, StepIdx};

#[test]
fn checkpoint_compares_all_three_counters_without_narrowing() -> crate::test_assertions::TestResult
{
    let counters = RecoveredFrameCounters {
        executed: u64::MAX,
        parallel_in_flight: 2,
        max_parallel_in_flight: u16::MAX,
    };
    let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 1, 1)?.checkpoint_v1();
    frame.executed = u64::MAX;
    frame.parallel_in_flight = 2;
    frame.max_parallel_in_flight = u16::MAX;
    check_condition!(counters.matches_checkpoint(&frame));
    frame.executed = u64::from(u32::MAX);
    check_condition!(!counters.matches_checkpoint(&frame));
    frame.executed = u64::MAX;
    frame.parallel_in_flight = 1;
    check_condition!(!counters.matches_checkpoint(&frame));
    frame.parallel_in_flight = 2;
    frame.max_parallel_in_flight -= 1;
    check_condition!(!counters.matches_checkpoint(&frame));
    Ok(())
}

#[test]
fn abandonment_includes_join_but_not_start_for_both_steps() {
    let points = [0, 1, 2, 3, u16::MAX - 1, u16::MAX];
    for start in points {
        for join in points {
            let group = OpenGroup {
                start: StepIdx::new(start),
                join: StepIdx::new(join),
                branches: 2,
            };
            let inside = (u32::from(start) + 1)..=u32::from(join);
            for failed in points {
                for handler in points {
                    assert_eq!(
                        group.is_abandoned_by(StepIdx::new(failed), StepIdx::new(handler)),
                        inside.contains(&u32::from(failed))
                            && !inside.contains(&u32::from(handler)),
                        "({start}, {join}] {failed} -> {handler}"
                    );
                }
            }
        }
    }
}
