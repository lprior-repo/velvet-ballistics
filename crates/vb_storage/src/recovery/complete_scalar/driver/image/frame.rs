use super::{Driver, ReplayImage, unfit};
use crate::recovery::RecoveryResult;
use vb_core::{CompiledWorkflow, RunFrame};

pub(super) fn fitting_frame(
    plan: &CompiledWorkflow,
    image: &ReplayImage,
    fresh: &Driver<'_>,
) -> RecoveryResult<RunFrame> {
    let frame = &image.frame;
    let steps = usize::from(plan.node_count());
    let fits = frame.run_id == image.run
        && frame.states.len() == steps
        && image.action_attempts.len() == steps
        && image.action_calls.len() == steps
        && frame.slots.len() == usize::from(plan.slot_count())
        && frame.max_parallel_in_flight == fresh.frame.max_parallel_in_flight()
        && frame.executed <= fresh.max_total_steps
        && image.run_attempt > 0;
    if !fits {
        return Err(unfit(plan));
    }
    RunFrame::from_checkpoint_v1(frame.clone()).map_err(|_| unfit(plan))
}
