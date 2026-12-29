use std::collections::VecDeque;
use vb_core::{RunId, WorkflowDigest};
use vb_runtime::runtime::RuntimeOccupancy;

/// The most runs that wait for a place. Further ones are set aside by name.
pub(in crate::ipc_serve) const WAITING_RUN_LIMIT: usize = vb_runtime::queries::WAITING_RUN_LIMIT;

#[derive(Clone, Copy, Debug)]
pub(in crate::ipc_serve) struct StoredRun {
    pub(in crate::ipc_serve) run: RunId,
    pub(in crate::ipc_serve) artifact: Option<WorkflowDigest>,
}

/// Runs that found the engine full, oldest first. A run that finds it full again
/// goes to the back, and no run is tried again before something has ended.
#[derive(Debug, Default)]
pub(in crate::ipc_serve) struct WaitingRuns {
    runs: VecDeque<StoredRun>,
    /// How many of `runs` were not tried since something last ended.
    untried: usize,
    held: RuntimeOccupancy,
}

impl WaitingRuns {
    pub(in crate::ipc_serve) fn len(&self) -> usize {
        self.runs.len()
    }

    pub(in crate::ipc_serve) fn first(&self) -> Option<RunId> {
        self.runs.front().map(|stored| stored.run)
    }

    pub(in crate::ipc_serve) fn push(&mut self, stored: StoredRun) {
        self.runs.push_back(stored);
    }

    /// Notes what the engine holds now. If that is less than before, a run that
    /// was refused may fit.
    pub(super) fn watch(&mut self, now: RuntimeOccupancy) {
        if something_ended(self.held, now) {
            self.untried = self.runs.len();
        }
        self.held = now;
    }

    pub(super) fn next_run(&self) -> Option<RunId> {
        (self.untried > 0).then(|| self.first()).flatten()
    }

    pub(super) fn take_next(&mut self) -> Option<StoredRun> {
        self.untried = self.untried.saturating_sub(1);
        self.runs.pop_front()
    }
}

const fn something_ended(before: RuntimeOccupancy, now: RuntimeOccupancy) -> bool {
    now.runs < before.runs || now.gates < before.gates
}
