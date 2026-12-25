//     (a structural projection of `crates/vb_storage/src/recovery/types/replay.rs:17-231`, with type, visibility, and derive substitutions)
//   - `ActionReplayTracker` (production type)
//                            <- crates/vb_storage/src/recovery/types/replay.rs:17-23
//   - `ActionReplayTracker::new`
//                            <- crates/vb_storage/src/recovery/types/replay.rs:51-59
//   - `ActionReplayTracker::mark_completed`
//                            <- crates/vb_storage/src/recovery/types/replay.rs:121-123
//   - `ActionReplayTracker::mark_failed`
//                            <- crates/vb_storage/src/recovery/types/replay.rs:207-209
//   - `ActionReplayTracker::is_resolved`
//                            <- crates/vb_storage/src/recovery/types/replay.rs:222-224
//   - `ActionReplayTracker::has_completed`
//                            <- crates/vb_storage/src/recovery/types/replay.rs:212-214
//   - `ActionReplayTracker::has_failed`
//                            <- crates/vb_storage/src/recovery/types/replay.rs:217-219
//   - `spec_is_resolved`            <- production `is_resolved` (crates/vb_storage/src/recovery/types/replay.rs:222-224)
//   - `spec_mark_completed`         <- production `mark_completed` (crates/vb_storage/src/recovery/types/replay.rs:121-123)
//   - `spec_mark_failed`            <- production `mark_failed` (crates/vb_storage/src/recovery/types/replay.rs:207-209)
//                                      crates/vb_storage/src/recovery/replay/core.rs:57-84
//                                      crates/vb_storage/src/recovery/replay/core.rs:217-226
// (structural projection of `crates/vb_storage/src/recovery/types/replay.rs:17-231`, with type, visibility, and derive substitutions)
#[path = "extern_idempotency_replay_tracker.rs"]
mod production;

pub use vb_storage::JournalEvent;

use vstd::prelude::*;

verus! {

pub use production::ActionReplayTracker;
pub use production::prod_src::ActionId as SpecActionId;
pub use production::prod_src::StepIdx as SpecStepIdx;

// `crates/vb_storage/src/recovery/types/replay.rs:17-23`. The struct
#[verifier::external_type_specification]
pub struct ExActionReplayTracker(production::ActionReplayTracker);

#[verifier::external_type_specification]
pub struct ExActionScheduleEvidence(pub production::prod_src::ActionScheduleEvidence);

#[verifier::external_type_specification]
pub struct ExActionCompletionEvidence(pub production::prod_src::ActionCompletionEvidence);

#[verifier::external_type_specification]
#[verifier::external_body]
pub struct ExWorkflowDigest(pub production::prod_src::WorkflowDigest);

#[verifier::external_type_specification]
#[verifier::external_body]
pub struct ExRunId(vb_core::RunId);

#[verifier::external_type_specification]
#[verifier::external_body]
pub struct ExSeqNo(vb_core::SeqNo);

#[verifier::external_type_specification]
pub struct ExActionTicket(pub production::prod_src::ActionTicket);

#[verifier::external_type_specification]
#[verifier::external_body]
pub struct ExSlotIdx(pub production::prod_src::SlotIdx);

#[verifier::external_type_specification]
pub struct ExTaint(pub production::prod_src::Taint);

// `ActionId` `crates/vb_core/src/ids/mod.rs:52`.
#[verifier::external_type_specification]
#[verifier::external_body]
pub struct ExActionId(SpecActionId);

// `StepIdx` `crates/vb_core/src/ids/mod.rs:49`.
#[verifier::external_type_specification]
#[verifier::external_body]
pub struct ExStepIdx(SpecStepIdx);

// The production newtypes keep their field private, so the proof names the
// value that `ActionId::get` and `StepIdx::get` return instead of reading it.
pub uninterp spec fn action_index(action: SpecActionId) -> int;

pub uninterp spec fn step_index(step: SpecStepIdx) -> int;

pub enum ReplayActionOutcome {
    Continue,
    BlockNonIdempotentAction,
}

// `crates/vb_storage/src/recovery/types/replay.rs:222-224`:
pub open spec fn spec_is_resolved(
    completed: Set<(int, int)>,
    failed: Set<(int, int)>,
    action: int,
    step: int,
) -> bool {
    completed.contains((action, step)) || failed.contains((action, step))
}

// `crates/vb_storage/src/recovery/types/replay.rs:121-123`
pub open spec fn spec_mark_completed(
    completed: Set<(int, int)>,
    failed: Set<(int, int)>,
    action: int,
    step: int,
) -> (Set<(int, int)>, Set<(int, int)>) {
    (completed.insert((action, step)), failed)
}

// `crates/vb_storage/src/recovery/types/replay.rs:207-209`
pub open spec fn spec_mark_failed(
    completed: Set<(int, int)>,
    failed: Set<(int, int)>,
    action: int,
    step: int,
) -> (Set<(int, int)>, Set<(int, int)>) {
    (completed, failed.insert((action, step)))
}

// Resolution projection of retry_authority.rs::consume_retry. Membership
// denotes a pending next attempt. The schedule and ticket checks (including
// the attempt number) are abstracted by evidence_matches. This models the
// state effect only, including no change on rejection or absent authority.
pub open spec fn spec_consume_retry(
    completed: Set<(int, int)>,
    failed: Set<(int, int)>,
    pending: Set<(int, int)>,
    key: (int, int),
    evidence_matches: bool,
) -> (Set<(int, int)>, Set<(int, int)>) {
    if pending.contains(key) && failed.contains(key) && !completed.contains(key)
        && evidence_matches {
        (failed.remove(key), pending.remove(key))
    } else {
        (failed, pending)
    }
}

pub proof fn proof_retry_resolution_boundary(
    completed: Set<(int, int)>,
    failed: Set<(int, int)>,
    pending: Set<(int, int)>,
    key: (int, int),
    observed: (int, int),
    evidence_matches: bool,
)
    ensures
        ({
            let (next_failed, next_pending) = spec_consume_retry(
                completed,
                failed,
                pending,
                key,
                evidence_matches,
            );
            let consumed = failed.contains(key) && !completed.contains(key) && pending.contains(key)
                && evidence_matches;
            &&& (!consumed ==> (next_failed == failed && next_pending == pending))
            &&& (consumed ==> !spec_is_resolved(completed, next_failed, key.0, key.1))
            &&& (consumed ==> !next_pending.contains(key))
            &&& (observed != key ==> (spec_is_resolved(
                completed,
                next_failed,
                observed.0,
                observed.1,
            ) == spec_is_resolved(completed, failed, observed.0, observed.1)
                && next_pending.contains(observed) == pending.contains(
                observed,
            )))
            // A subsequent failure cannot reuse authority from this attempt.
            &&& (consumed ==> spec_consume_retry(
                completed,
                next_failed.insert(key),
                next_pending,
                key,
                true,
            ) == (next_failed.insert(key), next_pending))
        }),
{
}

// Legacy ActionScheduled uses reject_if_resolved, independent of idempotency.
// Ticketed retries consume durable authority before testing resolution.
pub open spec fn spec_legacy_schedule_allowed(
    completed: Set<(int, int)>,
    failed: Set<(int, int)>,
    action: int,
    step: int,
) -> bool {
    !spec_is_resolved(completed, failed, action, step)
}

// `crates/vb_storage/src/recovery/replay/core.rs:136-138`.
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

// `crates/vb_storage/src/recovery/replay/core.rs:157-161`.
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

// `crates/vb_storage/src/recovery/replay/core.rs:162-166`.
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

// `crates/vb_storage/src/recovery/types/replay.rs:212-214`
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
            &&& action_index(key.0) == action
            &&& step_index(key.1) == step
            &&& tracker.completed@.contains(key)
        }
}

// `crates/vb_storage/src/recovery/types/replay.rs:217-219`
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
            &&& action_index(key.0) == action
            &&& step_index(key.1) == step
            &&& tracker.failed@.contains(key)
        }
}

// `crates/vb_storage/src/recovery/types/replay.rs:222-224`.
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

// `crates/vb_storage/src/recovery/types/replay.rs:121-123`
pub assume_specification[ production::ActionReplayTracker::mark_completed ](
    tracker: &mut production::ActionReplayTracker,
    action: SpecActionId,
    step: SpecStepIdx,
)
    requires
        spec_action_step_in_range(action_index(action), step_index(step)),
    ensures
        spec_has_completed(*final(tracker), action_index(action), step_index(step)),
        forall|a: int, s: int|
            spec_action_step_in_range(a, s) && (a != action_index(action) || s != step_index(step))
                ==> spec_has_completed(*old(tracker), a, s) == spec_has_completed(
                *final(tracker),
                a,
                s,
            ),
        forall|a: int, s: int|
            spec_action_step_in_range(a, s) ==> spec_has_failed(*old(tracker), a, s)
                == spec_has_failed(*final(tracker), a, s),
;

// `crates/vb_storage/src/recovery/types/replay.rs:207-209`
pub assume_specification[ production::ActionReplayTracker::mark_failed ](
    tracker: &mut production::ActionReplayTracker,
    action: SpecActionId,
    step: SpecStepIdx,
)
    requires
        spec_action_step_in_range(action_index(action), step_index(step)),
    ensures
        spec_has_failed(*final(tracker), action_index(action), step_index(step)),
        forall|a: int, s: int|
            spec_action_step_in_range(a, s) && (a != action_index(action) || s != step_index(step))
                ==> spec_has_failed(*old(tracker), a, s) == spec_has_failed(*final(tracker), a, s),
        forall|a: int, s: int|
            spec_action_step_in_range(a, s) ==> spec_has_completed(*old(tracker), a, s)
                == spec_has_completed(*final(tracker), a, s),
;

// `crates/vb_storage/src/recovery/types/replay.rs:222-224`
pub assume_specification[ production::ActionReplayTracker::is_resolved ](
    tracker: &production::ActionReplayTracker,
    action: SpecActionId,
    step: SpecStepIdx,
) -> (result: bool)
    requires
        spec_action_step_in_range(action_index(action), step_index(step)),
    ensures
        result == spec_tracker_is_resolved(*tracker, action_index(action), step_index(step)),
;

// `crates/vb_storage/src/recovery/types/replay.rs:212-214`
pub assume_specification[ production::ActionReplayTracker::has_completed ](
    tracker: &production::ActionReplayTracker,
    action: SpecActionId,
    step: SpecStepIdx,
) -> (result: bool)
    requires
        spec_action_step_in_range(action_index(action), step_index(step)),
    ensures
        result == spec_has_completed(*tracker, action_index(action), step_index(step)),
;

// `crates/vb_storage/src/recovery/types/replay.rs:217-219`
pub assume_specification[ production::ActionReplayTracker::has_failed ](
    tracker: &production::ActionReplayTracker,
    action: SpecActionId,
    step: SpecStepIdx,
) -> (result: bool)
    requires
        spec_action_step_in_range(action_index(action), step_index(step)),
    ensures
        result == spec_has_failed(*tracker, action_index(action), step_index(step)),
;

pub exec fn wrapper_mark_completed_makes_resolved(
    tracker: &mut production::ActionReplayTracker,
    action: SpecActionId,
    step: SpecStepIdx,
)
    requires
        spec_action_step_in_range(action_index(action), step_index(step)),
    ensures
        spec_has_completed(*final(tracker), action_index(action), step_index(step)),
        spec_tracker_is_resolved(*final(tracker), action_index(action), step_index(step)),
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
        spec_action_step_in_range(action_index(action), step_index(step)),
    ensures
        spec_has_failed(*final(tracker), action_index(action), step_index(step)),
        spec_tracker_is_resolved(*final(tracker), action_index(action), step_index(step)),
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
        spec_action_step_in_range(action_index(old_a), step_index(old_s)),
        spec_action_step_in_range(action_index(new_a), step_index(new_s)),
        spec_tracker_is_resolved(*old(tracker), action_index(old_a), step_index(old_s)),
    ensures
        spec_tracker_is_resolved(*final(tracker), action_index(old_a), step_index(old_s)),
        spec_tracker_is_resolved(*final(tracker), action_index(new_a), step_index(new_s)),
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
        spec_action_step_in_range(action_index(old_a), step_index(old_s)),
        spec_action_step_in_range(action_index(new_a), step_index(new_s)),
        spec_tracker_is_resolved(*old(tracker), action_index(old_a), step_index(old_s)),
    ensures
        spec_tracker_is_resolved(*final(tracker), action_index(old_a), step_index(old_s)),
        spec_tracker_is_resolved(*final(tracker), action_index(new_a), step_index(new_s)),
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

pub proof fn proof_legacy_guard_matches_replay(
    completed: Set<(int, int)>,
    failed: Set<(int, int)>,
    action: int,
    step: int,
)
    ensures
        spec_legacy_schedule_allowed(completed, failed, action, step) == (
        spec_replay_action_scheduled(completed, failed, action, step)
            == ReplayActionOutcome::Continue),
{
}

pub proof fn proof_unresolved_action_may_be_scheduled(
    completed: Set<(int, int)>,
    failed: Set<(int, int)>,
    action: int,
    step: int,
)
    requires
        !completed.contains((action, step)) && !failed.contains((action, step)),
    ensures
        spec_legacy_schedule_allowed(completed, failed, action, step) == true,
{
}

pub proof fn proof_legacy_guard_rejects_all_resolved_actions(
    completed: Set<(int, int)>,
    failed: Set<(int, int)>,
    action: int,
    step: int,
)
    requires
        completed.contains((action, step)) || failed.contains((action, step)),
    ensures
        !spec_legacy_schedule_allowed(completed, failed, action, step),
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

} // verus!
