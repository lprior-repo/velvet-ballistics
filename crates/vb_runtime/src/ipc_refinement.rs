#![forbid(unsafe_code)]

use vb_core::ids::{RunId, WorkflowDigest};
use vb_core::policy::RuntimePolicy;

use crate::admission::RunAdmission;

use crate::shard::ShardStatus;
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

    use vb_core::capability::CapabilitySet;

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

        check_condition!(
            refined.is_refined(),
            "empty queue should satisfy capacity facts"
        );
        check_assert_eq!(refined.len, 0);
        check_assert_eq!(refined.remaining_capacity, 2);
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
