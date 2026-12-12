#[path = "extern_idempotency_replay_tracker.rs"]
mod production;

use vstd::prelude::*;

verus! {

pub use production::ActionReplayTracker;
pub use production::prod_src::ActionId as SpecActionId;
pub use production::prod_src::StepIdx as SpecStepIdx;

#[verifier::external_type_specification]
pub struct ExActionReplayTracker(production::ActionReplayTracker);

#[verifier::external_type_specification]
pub struct ExActionScheduleEvidence(pub production::prod_src::ActionScheduleEvidence);

#[verifier::external_type_specification]
pub struct ExActionCompletionEvidence(pub production::prod_src::ActionCompletionEvidence);

#[verifier::external_type_specification]
pub struct ExWorkflowDigest(pub production::prod_src::WorkflowDigest);

#[verifier::external_type_specification]
pub struct ExActionTicket(pub production::prod_src::ActionTicket);

#[verifier::external_type_specification]
pub struct ExSlotIdx(pub production::prod_src::SlotIdx);

#[verifier::external_type_specification]
pub struct ExTaint(pub production::prod_src::Taint);

#[verifier::external_type_specification]
pub struct ExActionId(SpecActionId);

#[verifier::external_type_specification]
pub struct ExStepIdx(SpecStepIdx);

pub enum ReplayActionOutcome {
    Continue,
    BlockNonIdempotentAction,
}

pub open spec fn spec_is_resolved(
    completed: Set<(int, int)>,
    failed: Set<(int, int)>,
    action: int,
    step: int,
) -> bool {
    completed.contains((action, step)) || failed.contains((action, step))
}

pub open spec fn spec_mark_completed(
    completed: Set<(int, int)>,
    failed: Set<(int, int)>,
    action: int,
    step: int,
) -> (Set<(int, int)>, Set<(int, int)>) {
    (completed.insert((action, step)), failed)
}

pub open spec fn spec_mark_failed(
    completed: Set<(int, int)>,
    failed: Set<(int, int)>,
    action: int,
    step: int,
) -> (Set<(int, int)>, Set<(int, int)>) {
    (completed, failed.insert((action, step)))
}

pub open spec fn spec_retry_allowed(
    completed: Set<(int, int)>,
    failed: Set<(int, int)>,
    action: int,
    step: int,
    is_idempotent: bool,
) -> bool {
    !spec_is_resolved(completed, failed, action, step) || is_idempotent
}

pub open spec fn spec_replay_action_scheduled(
    completed: Set<(int, int)>,
    failed: Set<(int, int)>,
    action: int,
    step: int,
) -> ReplayActionOutcome {
    if spec_is_resolved(completed, failed, action, step) {
        ReplayActionOutcome::BlockNonIdempotentAction
    } else {
        ReplayActionOutcome::Continue
    }
}

pub open spec fn spec_replay_action_completed(
    completed: Set<(int, int)>,
    failed: Set<(int, int)>,
    action: int,
    step: int,
) -> (ReplayActionOutcome, Set<(int, int)>, Set<(int, int)>) {
    if spec_is_resolved(completed, failed, action, step) {
        (ReplayActionOutcome::BlockNonIdempotentAction, completed, failed)
    } else {
        let new_c = spec_mark_completed(completed, failed, action, step).0;
        let new_f = spec_mark_completed(completed, failed, action, step).1;
        (ReplayActionOutcome::Continue, new_c, new_f)
    }
}

pub open spec fn spec_replay_action_failed(
    completed: Set<(int, int)>,
    failed: Set<(int, int)>,
    action: int,
    step: int,
) -> (ReplayActionOutcome, Set<(int, int)>, Set<(int, int)>) {
    if spec_is_resolved(completed, failed, action, step) {
        (ReplayActionOutcome::BlockNonIdempotentAction, completed, failed)
    } else {
        let new_c = spec_mark_failed(completed, failed, action, step).0;
        let new_f = spec_mark_failed(completed, failed, action, step).1;
        (ReplayActionOutcome::Continue, new_c, new_f)
    }
}

pub open spec fn spec_has_completed(
    tracker: production::ActionReplayTracker,
    action: int,
    step: int,
) -> bool
    recommends
        0 <= action < 65536 && 0 <= step < 65536,
{
    exists|key: (SpecActionId, SpecStepIdx)|
        {
            &&& key.0.0 as int == action
            &&& key.1.0 as int == step
            &&& tracker.completed@.contains(key)
        }
}

pub open spec fn spec_has_failed(
    tracker: production::ActionReplayTracker,
    action: int,
    step: int,
) -> bool
    recommends
        0 <= action < 65536 && 0 <= step < 65536,
{
    exists|key: (SpecActionId, SpecStepIdx)|
        {
            &&& key.0.0 as int == action
            &&& key.1.0 as int == step
            &&& tracker.failed@.contains(key)
        }
}

pub open spec fn spec_tracker_is_resolved(
    tracker: production::ActionReplayTracker,
    action: int,
    step: int,
) -> bool
    recommends
        0 <= action < 65536 && 0 <= step < 65536,
{
    spec_has_completed(tracker, action, step) || spec_has_failed(tracker, action, step)
}

pub open spec fn spec_action_step_in_range(action: int, step: int) -> bool {
    0 <= action < 65536 && 0 <= step < 65536
}

pub assume_specification[ production::ActionReplayTracker::mark_completed ](
    tracker: &mut production::ActionReplayTracker,
    action: SpecActionId,
    step: SpecStepIdx,
)
    requires
        spec_action_step_in_range(action.0 as int, step.0 as int),
    ensures

        spec_has_completed(*final(tracker), action.0 as int, step.0 as int),
        forall|a: int, s: int|
            spec_action_step_in_range(a, s) && (a != action.0 as int || s != step.0 as int)
                ==> spec_has_completed(*old(tracker), a, s) == spec_has_completed(
                *final(tracker),
                a,
                s,
            ),
        forall|a: int, s: int|
            spec_action_step_in_range(a, s) ==> spec_has_failed(*old(tracker), a, s)
                == spec_has_failed(*final(tracker), a, s),
;

pub assume_specification[ production::ActionReplayTracker::mark_failed ](
    tracker: &mut production::ActionReplayTracker,
    action: SpecActionId,
    step: SpecStepIdx,
)
    requires
        spec_action_step_in_range(action.0 as int, step.0 as int),
    ensures

        spec_has_failed(*final(tracker), action.0 as int, step.0 as int),
        forall|a: int, s: int|
            spec_action_step_in_range(a, s) && (a != action.0 as int || s != step.0 as int)
                ==> spec_has_failed(*old(tracker), a, s) == spec_has_failed(*final(tracker), a, s),
        forall|a: int, s: int|
            spec_action_step_in_range(a, s) ==> spec_has_completed(*old(tracker), a, s)
                == spec_has_completed(*final(tracker), a, s),
;

pub assume_specification[ production::ActionReplayTracker::is_resolved ](
    tracker: &production::ActionReplayTracker,
    action: SpecActionId,
    step: SpecStepIdx,
) -> (result: bool)
    requires
        spec_action_step_in_range(action.0 as int, step.0 as int),
    ensures
        result == spec_tracker_is_resolved(*tracker, action.0 as int, step.0 as int),
;

pub assume_specification[ production::ActionReplayTracker::has_completed ](
    tracker: &production::ActionReplayTracker,
    action: SpecActionId,
    step: SpecStepIdx,
) -> (result: bool)
    requires
        spec_action_step_in_range(action.0 as int, step.0 as int),
    ensures
        result == spec_has_completed(*tracker, action.0 as int, step.0 as int),
;

pub assume_specification[ production::ActionReplayTracker::has_failed ](
    tracker: &production::ActionReplayTracker,
    action: SpecActionId,
    step: SpecStepIdx,
) -> (result: bool)
    requires
        spec_action_step_in_range(action.0 as int, step.0 as int),
    ensures
        result == spec_has_failed(*tracker, action.0 as int, step.0 as int),
;

pub exec fn wrapper_mark_completed_makes_resolved(
    tracker: &mut production::ActionReplayTracker,
    action: SpecActionId,
    step: SpecStepIdx,
)
    requires
        spec_action_step_in_range(action.0 as int, step.0 as int),
    ensures
        spec_has_completed(*final(tracker), action.0 as int, step.0 as int),
        spec_tracker_is_resolved(*final(tracker), action.0 as int, step.0 as int),
        forall|a: int, s: int|
            spec_action_step_in_range(a, s) ==> spec_has_failed(*old(tracker), a, s)
                == spec_has_failed(*final(tracker), a, s),
{
    tracker.mark_completed(action, step);
}

pub exec fn wrapper_mark_failed_makes_resolved(
    tracker: &mut production::ActionReplayTracker,
    action: SpecActionId,
    step: SpecStepIdx,
)
    requires
        spec_action_step_in_range(action.0 as int, step.0 as int),
    ensures
        spec_has_failed(*final(tracker), action.0 as int, step.0 as int),
        spec_tracker_is_resolved(*final(tracker), action.0 as int, step.0 as int),
        forall|a: int, s: int|
            spec_action_step_in_range(a, s) ==> spec_has_completed(*old(tracker), a, s)
                == spec_has_completed(*final(tracker), a, s),
{
    tracker.mark_failed(action, step);
}

pub exec fn wrapper_resolution_monotone_under_completed(
    tracker: &mut production::ActionReplayTracker,
    old_a: SpecActionId,
    old_s: SpecStepIdx,
    new_a: SpecActionId,
    new_s: SpecStepIdx,
)
    requires
        spec_action_step_in_range(old_a.0 as int, old_s.0 as int),
        spec_action_step_in_range(new_a.0 as int, new_s.0 as int),
        spec_tracker_is_resolved(*old(tracker), old_a.0 as int, old_s.0 as int),
    ensures

        spec_tracker_is_resolved(*final(tracker), old_a.0 as int, old_s.0 as int),
        spec_tracker_is_resolved(*final(tracker), new_a.0 as int, new_s.0 as int),
        forall|a: int, s: int|
            spec_action_step_in_range(a, s) ==> spec_has_failed(*old(tracker), a, s)
                == spec_has_failed(*final(tracker), a, s),
{
    tracker.mark_completed(new_a, new_s);
}

pub exec fn wrapper_resolution_monotone_under_failed(
    tracker: &mut production::ActionReplayTracker,
    old_a: SpecActionId,
    old_s: SpecStepIdx,
    new_a: SpecActionId,
    new_s: SpecStepIdx,
)
    requires
        spec_action_step_in_range(old_a.0 as int, old_s.0 as int),
        spec_action_step_in_range(new_a.0 as int, new_s.0 as int),
        spec_tracker_is_resolved(*old(tracker), old_a.0 as int, old_s.0 as int),
    ensures

        spec_tracker_is_resolved(*final(tracker), old_a.0 as int, old_s.0 as int),
        spec_tracker_is_resolved(*final(tracker), new_a.0 as int, new_s.0 as int),
        forall|a: int, s: int|
            spec_action_step_in_range(a, s) ==> spec_has_completed(*old(tracker), a, s)
                == spec_has_completed(*final(tracker), a, s),
{
    tracker.mark_failed(new_a, new_s);
}

pub proof fn proof_resolved_action_monotonic(
    completed: Set<(int, int)>,
    failed: Set<(int, int)>,
    action: int,
    step: int,
)
    requires
        !completed.contains((action, step)) && !failed.contains((action, step)),
    ensures
        spec_is_resolved(completed, failed, action, step) == false,
        spec_is_resolved(
            spec_mark_completed(completed, failed, action, step).0,
            spec_mark_completed(completed, failed, action, step).1,
            action,
            step,
        ) == true,
{
    assert(spec_mark_completed(completed, failed, action, step).0.contains((action, step)));
}

pub proof fn proof_resolved_non_idempotent_not_rescheduled()
    ensures
        !spec_retry_allowed(
            Set::<(int, int)>::empty().insert((0, 0)),
            Set::<(int, int)>::empty(),
            0,
            0,
            false,
        ),
{
}

pub proof fn proof_unresolved_action_may_be_scheduled(
    completed: Set<(int, int)>,
    failed: Set<(int, int)>,
    action: int,
    step: int,
    is_idempotent: bool,
)
    requires
        !completed.contains((action, step)) && !failed.contains((action, step)),
    ensures
        spec_retry_allowed(completed, failed, action, step, is_idempotent) == true,
{
}

pub proof fn proof_resolved_idempotent_retry_is_only_collapsed_observation(
    completed: Set<(int, int)>,
    failed: Set<(int, int)>,
    action: int,
    step: int,
)
    requires
        completed.contains((action, step)) || failed.contains((action, step)),
    ensures
        spec_retry_allowed(completed, failed, action, step, true) == true,
{
}

pub proof fn proof_replay_scheduled_blocks_resolved(
    completed: Set<(int, int)>,
    failed: Set<(int, int)>,
    action: int,
    step: int,
)
    requires
        completed.contains((action, step)) || failed.contains((action, step)),
    ensures
        spec_replay_action_scheduled(completed, failed, action, step)
            == ReplayActionOutcome::BlockNonIdempotentAction,
{
}

pub proof fn proof_replay_completed_marks_unresolved(
    completed: Set<(int, int)>,
    failed: Set<(int, int)>,
    action: int,
    step: int,
)
    requires
        !completed.contains((action, step)) && !failed.contains((action, step)),
    ensures
        spec_replay_action_completed(completed, failed, action, step).0
            == ReplayActionOutcome::Continue,
        spec_replay_action_completed(completed, failed, action, step).1.contains((action, step)),
        spec_is_resolved(
            spec_replay_action_completed(completed, failed, action, step).1,
            spec_replay_action_completed(completed, failed, action, step).2,
            action,
            step,
        ),
{
}

pub proof fn proof_replay_failed_marks_unresolved(
    completed: Set<(int, int)>,
    failed: Set<(int, int)>,
    action: int,
    step: int,
)
    requires
        !completed.contains((action, step)) && !failed.contains((action, step)),
    ensures
        spec_replay_action_failed(completed, failed, action, step).0
            == ReplayActionOutcome::Continue,
        spec_replay_action_failed(completed, failed, action, step).2.contains((action, step)),
        spec_is_resolved(
            spec_replay_action_failed(completed, failed, action, step).1,
            spec_replay_action_failed(completed, failed, action, step).2,
            action,
            step,
        ),
{
}

fn main() {
}

}
