#![forbid(unsafe_code)]

use std::time::Instant;

use vb_core::ids::{RunId, WorkflowDigest};
use vb_core::policy::RuntimePolicy;

use crate::admission::RunAdmission;

use crate::shard::ShardStatus;
use crate::shard::timer_wheel::TimerWheel;
use crate::shard::types::{
    MAX_COMMAND_QUEUE_CAPACITY, RuntimeEvent, RuntimeState, ShardCommandQueue,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StrictAdmissionRefinement {
    pub artifact_digest_matches: bool,
    pub run_id_matches: bool,
    pub policy_matches: bool,
}

impl StrictAdmissionRefinement {
    #[must_use]
    pub const fn is_refined(self) -> bool {
        self.artifact_digest_matches && self.run_id_matches && self.policy_matches
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueueCapacityRefinement {
    pub len: usize,
    pub capacity: usize,
    pub remaining_capacity: usize,
    pub is_full: bool,
    pub bounded_capacity: usize,
}

impl QueueCapacityRefinement {
    #[must_use]
    pub const fn is_refined(self) -> bool {
        self.len <= self.capacity
            && self.capacity <= self.bounded_capacity
            && self.remaining_capacity == self.capacity.saturating_sub(self.len)
            && self.is_full == (self.len == self.capacity)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalTransitionRefinement {
    pub event_is_terminal: bool,
    pub state_is_resumable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimerRefinement {
    pub before_len: usize,
    pub after_len: usize,
    pub fired_count: usize,
    pub run_still_pending: bool,
}

impl TimerRefinement {
    #[must_use]
    pub const fn fire_is_refined(self) -> bool {
        self.after_len <= self.before_len
            && self.fired_count <= self.before_len
            && self.before_len.saturating_sub(self.after_len) == self.fired_count
    }

    #[must_use]
    pub const fn cancel_is_refined(self) -> bool {
        self.after_len <= self.before_len && !self.run_still_pending
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShutdownRefinement {
    pub shutting_down: bool,
    pub running: bool,
}

impl ShutdownRefinement {
    #[must_use]
    pub const fn admission_closed(self) -> bool {
        self.shutting_down
    }
}

#[must_use]
pub fn strict_admission_refinement(
    admission: &RunAdmission,
    expected_digest: WorkflowDigest,
    expected_run: RunId,
    expected_policy: RuntimePolicy,
) -> StrictAdmissionRefinement {
    StrictAdmissionRefinement {
        artifact_digest_matches: admission.artifact_digest() == expected_digest,
        run_id_matches: admission.run_id() == expected_run,
        policy_matches: admission.policy() == expected_policy,
    }
}

#[must_use]
pub fn queue_capacity_refinement(queue: &ShardCommandQueue) -> QueueCapacityRefinement {
    QueueCapacityRefinement {
        len: queue.len(),
        capacity: queue.capacity(),
        remaining_capacity: queue.remaining_capacity(),
        is_full: queue.is_full(),
        bounded_capacity: MAX_COMMAND_QUEUE_CAPACITY,
    }
}

#[must_use]
pub fn terminal_transition_refinement(
    event: RuntimeEvent,
    state: RuntimeState,
) -> TerminalTransitionRefinement {
    TerminalTransitionRefinement {
        event_is_terminal: event.is_terminal(),
        state_is_resumable: state.is_resumable(),
    }
}

pub fn timer_fire_refinement(wheel: &mut TimerWheel, now: Instant, run: RunId) -> TimerRefinement {
    let before_len = wheel.len();
    let fired_count = wheel.fire_expired(now).len();
    let after_len = wheel.len();
    TimerRefinement {
        before_len,
        after_len,
        fired_count,
        run_still_pending: wheel.get_kind(run).is_some(),
    }
}

pub fn timer_cancel_refinement(wheel: &mut TimerWheel, run: RunId) -> TimerRefinement {
    let before_len = wheel.len();
    let _cancelled = wheel.cancel(run);
    let after_len = wheel.len();
    TimerRefinement {
        before_len,
        after_len,
        fired_count: 0,
        run_still_pending: wheel.get_kind(run).is_some(),
    }
}

#[must_use]
pub const fn shutdown_refinement(status: ShardStatus) -> ShutdownRefinement {
    ShutdownRefinement {
        shutting_down: status.shutting_down,
        running: status.running,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::num::NonZeroUsize;
    use std::time::Duration;

    use vb_core::capability::CapabilitySet;

    use crate::shard::timer_wheel::TimerWheel;
    use crate::shard::types::PendingTimerKind;

    #[test]
    fn strict_admission_refinement_binds_production_accessors() {
        let digest = WorkflowDigest::from_bytes([7; 32]);
        let run = RunId::new(9);
        let policy = RuntimePolicy::Strict;
        let admission = RunAdmission::new(digest, run, CapabilitySet::empty(), policy);

        let refined = strict_admission_refinement(&admission, digest, run, policy);

        assert!(
            refined.is_refined(),
            "production admission fields should match"
        );
    }

    #[test]
    fn queue_capacity_refinement_binds_production_queue_accessors() -> Result<(), String> {
        let capacity = NonZeroUsize::new(2).map_or(1, NonZeroUsize::get);
        let queue = ShardCommandQueue::new(capacity);
        let Ok(queue) = queue else {
            return Err("the test could not be set up".to_owned());
        };

        let refined = queue_capacity_refinement(&queue);

        assert!(
            refined.is_refined(),
            "empty queue should satisfy capacity facts"
        );
        assert_eq!(refined.len, 0);
        assert_eq!(refined.remaining_capacity, 2);
        Ok(())
    }

    #[test]
    fn terminal_transition_refinement_binds_event_predicates() {
        let refined =
            terminal_transition_refinement(RuntimeEvent::DriveFinished, RuntimeState::Resumable);

        assert!(refined.event_is_terminal, "DriveFinished is terminal");
        assert!(refined.state_is_resumable, "Resumable state is resumable");
    }

    #[test]
    fn timer_refinement_binds_fire_and_cancel_operations() {
        let mut wheel = TimerWheel::new();
        let run = RunId::new(1);
        let now = Instant::now();
        assert_eq!(wheel.insert(run, now, PendingTimerKind::Wait), Ok(()));

        let fired = timer_fire_refinement(&mut wheel, now + Duration::from_millis(1), run);

        assert!(
            fired.fire_is_refined(),
            "fire must account for pending decrease"
        );
        assert_eq!(fired.before_len, 1);
        assert_eq!(fired.after_len, 0);
        assert_eq!(fired.fired_count, 1);

        assert_eq!(
            wheel.insert(run, now + Duration::from_secs(1), PendingTimerKind::Ask),
            Ok(())
        );
        let cancelled = timer_cancel_refinement(&mut wheel, run);

        assert!(
            cancelled.cancel_is_refined(),
            "cancel must remove run timer"
        );
        assert_eq!(cancelled.before_len, 1);
        assert_eq!(cancelled.after_len, 0);
    }

    #[test]
    fn shutdown_refinement_binds_status_flag() {
        let status = ShardStatus {
            health: crate::shard::ShardHealth::ShuttingDown,
            running: false,
            shutting_down: true,
            command_queue_depth: 0,
            command_queue_capacity: 1,
            active_runs: 0,
            active_usage: vb_core::AggregateResourceUsage::default(),
            aggregate_capacity: None,
            max_active_runs: 1,
            trace_capacity: 1,
            trace_dropped: 0,
            step_budget_per_tick: 1,
            runtime_policy: RuntimePolicy::Strict,
        };

        let refined = shutdown_refinement(status);

        assert!(refined.admission_closed(), "shutdown closes admission");
        assert!(!refined.running, "shutdown status is not running");
    }
}
