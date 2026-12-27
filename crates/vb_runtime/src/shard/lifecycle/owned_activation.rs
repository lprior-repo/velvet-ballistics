#[path = "owned_activation/prefix.rs"]
mod prefix;
#[path = "owned_activation/prepare.rs"]
mod prepare;

use crate::shard::{RuntimeState, Shard};
use crate::{RuntimeError, RuntimeResult};
#[cfg(test)]
pub(crate) use prefix::validate_pristine_prefix_events;
use vb_core::{RunId, RuntimePolicy, WorkflowDigest};

pub(crate) struct VerifiedOwnedQueueDepth {
    run: RunId,
    source: WorkflowDigest,
    depth: Option<u32>,
}

impl VerifiedOwnedQueueDepth {
    pub(crate) fn matches(&self, run: RunId, source: WorkflowDigest) -> bool {
        self.run == run && self.source == source
    }

    pub(crate) const fn depth(&self) -> Option<u32> {
        self.depth
    }
}

impl Shard {
    pub(crate) fn preflight_owned_activation(
        &self,
        run: RunId,
        source: WorkflowDigest,
    ) -> RuntimeResult<VerifiedOwnedQueueDepth> {
        self.validate_owned_activation_capacity(run)?;
        let prepared = prefix::load(self, run, source)?;
        let depth = prepared
            .admission
            .budget()
            .map(|budget| budget.max_queue_depth);
        Ok(VerifiedOwnedQueueDepth { run, source, depth })
    }

    pub(crate) fn handle_owned_activation(
        &mut self,
        run: RunId,
        source: WorkflowDigest,
    ) -> RuntimeResult<()> {
        self.validate_owned_activation_capacity(run)?;
        let accepted = prefix::load(self, run, source)?;
        self.prepare_run_slots(run)?;
        let next_seq = accepted.next_seq;
        let state = self.prepare_owned_state(run, accepted)?;
        self.publish_owned_activation(run, state, next_seq)
    }

    fn publish_owned_activation(
        &mut self,
        run: RunId,
        state: crate::shard::RunState,
        next_seq: vb_storage::EventSeq,
    ) -> RuntimeResult<()> {
        if let Err(error) = self.reserve_run_budget(run, state.admission.as_ref(), &state.workflow)
        {
            self.release_frame(state.frame);
            return Err(error);
        }
        if let Err(error) = self.publish_owned_state(run, state, next_seq) {
            self.release_admission_quota(run)?;
            return Err(error);
        }
        self.trace_ring
            .push(crate::trace::TraceEvent::RunSubmitted { run });
        self.counters.inc_submitted();
        match self.drive_run(run) {
            Ok(()) => Ok(()),
            Err(error) => {
                self.release_unowned_owned_activation_after_drive_failure(run)?;
                Err(error)
            }
        }
    }

    fn release_unowned_owned_activation_after_drive_failure(
        &mut self,
        run: RunId,
    ) -> RuntimeResult<()> {
        if self.run_state_contains(run)
            || self.checked_out_run_contains(run)
            || self.runtime_state_get(run).is_some()
        {
            return Ok(());
        }
        self.release_admission_quota(run)?;
        self.discard_journal_sequence(run);
        Ok(())
    }

    fn validate_owned_activation_capacity(&self, run: RunId) -> RuntimeResult<()> {
        if self.policy != RuntimePolicy::Strict {
            return Err(RuntimeError::UnsupportedOperation {
                operation: "owned_activation_strict_only",
            });
        }
        if self.journal.durability_profile() != Some(vb_storage::DurabilityProfile::Strict) {
            return Err(RuntimeError::UnsupportedOperation {
                operation: "owned_activation_requires_strict_journal",
            });
        }
        if self.control.shutting_down {
            return Err(RuntimeError::ShutdownInProgress);
        }
        if self.run_state_contains(run)
            || self.checked_out_run_contains(run)
            || self.runtime_state_get(run).is_some()
            || self.terminal_runs_contains(run)
        {
            return Err(RuntimeError::RunAlreadyExists);
        }
        if !crate::shard::run_table::has_room(self.active_run_count(), self.max_active_runs) {
            return Err(RuntimeError::ActiveRunCapacityExceeded {
                capacity: self.max_active_runs,
            });
        }
        self.journal.probe()
    }

    fn publish_owned_state(
        &mut self,
        run: RunId,
        state: crate::shard::RunState,
        next_seq: vb_storage::EventSeq,
    ) -> RuntimeResult<()> {
        let rollback_frame = state.frame.clone();
        if let Err(error) = self.seed_journal_sequence(run, next_seq) {
            self.release_frame(state.frame);
            return Err(error);
        }
        if let Err(error) = self.admit_run_state(run, state, RuntimeState::Initial) {
            self.release_frame(rollback_frame);
            self.discard_journal_sequence(run);
            return Err(error);
        }
        Ok(())
    }
}

#[cfg(test)]
mod drive_failure_cleanup_tests {
    use super::*;
    use crate::shard::ShardConfig;
    use vb_storage::EventSeq;

    type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

    fn test_shard() -> TestResult<Shard> {
        Ok(Shard::new(ShardConfig {
            command_queue_capacity: 64,
            trace_capacity: 64,
            step_budget_per_tick: 4,
            max_active_runs: 8,
            max_open_gates: 8,
            policy: RuntimePolicy::Relaxed,
        })?)
    }

    #[test]
    fn owned_activation_drive_failure_retains_checked_out_and_runtime_owned_accounting()
    -> proptest::test_runner::TestCaseResult {
        for runtime_only in [false, true] {
            let mut shard = test_shard()
                .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
            let run = RunId::new(72_201);
            shard.checked_out_run_insert(run)?;
            if runtime_only {
                shard.runtime_state_insert(run, RuntimeState::Running)?;
                shard.checked_out_run_remove(run);
            }
            let tenant = Some(vb_core::ids::TenantId::new(94));
            shard.charge_admission_quota(run, tenant, 5)?;
            shard.seed_journal_sequence(run, EventSeq::new(50))?;
            shard.release_unowned_owned_activation_after_drive_failure(run)?;
            proptest::prop_assert_eq!(shard.global_cost_usage(), 5);
            proptest::prop_assert_eq!(shard.journal_seq_get(run), Some(EventSeq::new(50)));
        }
        Ok(())
    }

    #[test]
    fn owned_activation_drive_failure_releases_unowned_accounting()
    -> proptest::test_runner::TestCaseResult {
        let mut shard = test_shard()
            .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
        let run = RunId::new(72_202);
        shard.charge_admission_quota(run, Some(vb_core::ids::TenantId::new(94)), 5)?;
        shard.seed_journal_sequence(run, EventSeq::new(50))?;
        shard.release_unowned_owned_activation_after_drive_failure(run)?;
        proptest::prop_assert_eq!(shard.global_cost_usage(), 0);
        proptest::prop_assert_eq!(shard.journal_seq_get(run), None);
        Ok(())
    }
}
