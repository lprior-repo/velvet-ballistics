use vb_core::ids::RunId;

use crate::trace::TraceEvent;
use crate::{RuntimeError, RuntimeResult};

use crate::shard::types::RunState;

impl crate::shard::Shard {
    pub(crate) fn finish_run_after_journaled(
        &mut self,
        run: RunId,
        state: RunState,
    ) -> RuntimeResult<()> {
        self.control
            .completion_capture
            .capture_terminal(run, &state);
        self.control
            .result_watch
            .settle(run, || crate::runtime::observe_result(&state));
        self.counters.inc_completed();
        self.complete_terminal_cleanup(run, state, TraceEvent::RunFinished { run })
    }

    pub(crate) fn fail_run_state_after_journaled(
        &mut self,
        run: RunId,
        state: RunState,
    ) -> RuntimeResult<()> {
        self.counters.inc_failed();
        self.complete_terminal_cleanup(run, state, TraceEvent::RunFailed { run })
    }

    /// Retires a run whose durable failure was committed while it stayed in
    /// the run map, so that a refused append had nothing to undo.
    pub(crate) fn retire_failed_run(&mut self, run: RunId, failed: RunState) -> RuntimeResult<()> {
        let checkout = self.checked_out_run_insert(run);
        let _live = self.run_state_remove(run);
        checkout.and(self.fail_run_state_after_journaled(run, failed))
    }

    /// Runs after a terminal event is durable. Every step is attempted: a
    /// refused membership or quota release is reported once the rest is done.
    fn complete_terminal_cleanup(
        &mut self,
        run: RunId,
        state: RunState,
        trace: TraceEvent,
    ) -> RuntimeResult<()> {
        self.control.result_watch.abandon(run);
        let _removed_timer = self.pending_timer_remove(run);
        let _removed_action = self.pending_action_remove(run);
        self.clear_pending_ask_authority(run);
        self.retire_run_gates(run);
        let membership = self.terminal_runs_insert(run).map(|_| ());
        self.checked_out_run_remove(run);
        self.runtime_state_remove(run);
        let quota = self.release_state_quota(run);
        self.add_executed_step_delta(run, state.frame.executed());
        self.trace_ring.push(trace);
        self.release_frame(state.frame);
        self.discard_journal_sequence(run);
        self.clear_executed_step_accounting(run);
        self.fencing_tokens.remove(run);
        membership.and(quota)
    }

    pub(crate) fn rollback_run_state_preserving_error(
        &mut self,
        operation: &'static str,
        run: RunId,
        state: RunState,
        original: RuntimeError,
    ) -> RuntimeResult<()> {
        match self.run_state_insert(run, state) {
            Ok(_) => Err(original),
            Err(rollback) => Err(RuntimeError::rollback_failed(operation, original, rollback)),
        }
    }
}
