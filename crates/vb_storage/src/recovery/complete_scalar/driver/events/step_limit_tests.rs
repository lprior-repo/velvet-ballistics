use super::super::{TraceReplayInput, TraceReplayMode, replay_driver};
use super::{Driver, E, K, RecoveryError};
use crate::EventSeq;
use crate::recovery::tests::deterministic_plan;
use crate::test_assertions::TestResult;
use vb_core::{CompiledWorkflow, RunId, SlotIdx, SlotValue, StepIdx};

const RUN: RunId = RunId::new(826);
fn driver(plan: &CompiledWorkflow) -> TestResult<Driver<'_>> {
    let input = TraceReplayInput {
        initial_inputs: &[],
        store_checkpoint: None,
        rewind_points: &[],
        mode: TraceReplayMode::Scalar,
    };
    Ok(replay_driver(plan, &input, &[], RUN)?)
}

#[test]
fn inclusive_post_dispatch_limit() -> TestResult {
    let plan = deterministic_plan()?;
    for (used, limit) in [
        (0, 0),
        (0, 1),
        (1, 0),
        (1, 1),
        (u64::MAX, u64::MAX - 1),
        (u64::MAX, u64::MAX),
    ] {
        let mut replay = driver(&plan)?;
        replay.frame.charge_executed(used)?;
        replay.max_total_steps = limit;
        let result = replay.validate_step_budget();
        if used <= limit {
            result?;
        } else {
            check_condition!(
                matches!(result,Err(RecoveryError::ReplayDivergence{step,detail}) if step==plan.entry() && detail=="bound trace exceeds workflow step budget")
            );
        }
        check_assert_eq!(replay.frame.executed(), used);
    }
    Ok(())
}

#[test]
fn dynamic_deadline_checked_before_schedule_but_not_resolution() -> TestResult {
    let mut parts = deterministic_plan()?.to_parts();
    let step = StepIdx::new(1);
    *parts.nodes.get_mut(1).ok_or("no copy")? = vb_core::workflow::node(
        step,
        K::WaitUntil {
            deadline_slot: SlotIdx::ZERO,
        },
        None,
        Some(StepIdx::new(2)),
    );
    parts.nodes.get_mut(2).ok_or("no finish")?.kind = K::Finish {
        result: SlotIdx::ZERO,
    };
    let plan = CompiledWorkflow::try_from_parts(parts)?;
    let mut replay = driver(&plan)?;
    replay.frame.set_pc(step)?;
    replay.frame.write_slot(SlotIdx::ZERO, SlotValue::I64(42))?;
    replay.start(step)?;
    let schedule = E::WaitScheduledEvent {
        run: RUN,
        seq: EventSeq::new(3),
        step,
        attempt: 1,
    };
    replay
        .frame
        .write_slot(SlotIdx::ZERO, SlotValue::Bool(false))?;
    check_condition!(
        matches!(replay.apply_wait_event(&schedule),Err(RecoveryError::ReplayDivergence{detail,..}) if detail.contains("deadline"))
    );
    check_assert_eq!(replay.waiting, None);
    replay.frame.write_slot(SlotIdx::ZERO, SlotValue::I64(42))?;
    replay.apply_wait_event(&schedule)?;
    check_assert_eq!(replay.waiting, Some((step, 1)));
    replay
        .frame
        .write_slot(SlotIdx::ZERO, SlotValue::Bool(false))?;
    replay.apply_wait_event(&E::WaitResolvedEvent {
        run: RUN,
        seq: EventSeq::new(4),
        step,
        attempt: 1,
    })?;
    check_assert_eq!(replay.waiting, None);
    check_assert_eq!(replay.frame.pc(), StepIdx::new(2));
    Ok(())
}
