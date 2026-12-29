use super::*;
use crate::run_compiled_runtime::secret_presence::AvailableNames;
use startup_policy::{RunOutcome, StartupStep};
use vb_core::RunId;
use vb_runtime::{RecoveryFault, RuntimeError};
use vb_storage::journal::startup_discovery::{StartupDiscoveryError, StartupRun, StartupRunState};

#[path = "startup_policy.rs"]
mod startup_policy;
#[path = "startup_waiting.rs"]
mod startup_waiting;
pub(super) use startup_waiting::{StoredRun, WAITING_RUN_LIMIT, WaitingRuns};

/// Per-run encoded byte limit. Startup reads one run at a time.
const RUN_ENCODED_BYTE_LIMIT: usize = 67_108_864;

/// A run left in the journal exactly as it is because it cannot be resumed.
#[derive(Debug)]
pub(super) struct SetAsideRun {
    pub(super) run: RunId,
    pub(super) reason: RuntimeError,
}

impl SetAsideRun {
    /// The reason in words. A record that does not decode came from a read, although
    /// the runtime carries every storage error as a failed append.
    pub(super) fn cause(&self) -> String {
        match &self.reason {
            RuntimeError::StorageJournalAppend { source } => {
                format!("a stored record cannot be used: {source}")
            }
            other => other.to_string(),
        }
    }
}

#[derive(Default)]
pub(super) struct StartupReport {
    pub(super) checkpoints: checkpoints::Checkpoints,
    pub(super) available_names: AvailableNames,
    pub(super) set_aside: Vec<SetAsideRun>,
    pub(super) expired: Vec<RunId>,
    /// Sound runs that the engine had no place for.
    pub(super) waiting: WaitingRuns,
}

impl StartupReport {
    fn set_aside(&mut self, run: RunId, reason: RuntimeError) {
        self.set_aside.push(SetAsideRun { run, reason });
    }

    /// Hands over what happened since the last call, for printing.
    pub(super) fn take_news(&mut self) -> (Vec<RunId>, Vec<SetAsideRun>) {
        (
            std::mem::take(&mut self.expired),
            std::mem::take(&mut self.set_aside),
        )
    }
}

/// What every recovery works on: the store, the engine and the secrets it may use.
pub(super) struct Recovery<'a> {
    pub(super) service: &'a IpcJournalService,
    pub(super) runtime: &'a mut vb_runtime::runtime::Runtime,
    pub(super) names: &'a mut AvailableNames,
}

/// One scan of the store, excluding finished runs.
pub(super) struct StoredRuns {
    /// The durability policy for new submissions over the socket: that of the runs which
    /// are still live, or else of the others, and strict when they differ. A stored run
    /// does not depend on it, each keeps the policy it was admitted under.
    pub(super) policy: RuntimePolicy,
    unfinished: Vec<StartupRun>,
}

impl StoredRuns {
    /// Forgets the runs behind `last`, as a server does that dies there.
    #[cfg(test)]
    pub(super) fn keep_until(&mut self, last: RunId) {
        self.unfinished.retain(|found| found.run <= last);
    }
}

pub(super) fn find_stored_runs(
    journal: &vb_storage::FjallJournal,
    max_rows_per_run: usize,
) -> Result<StoredRuns, vb_storage::JournalError> {
    let (mut live, mut others) = (None, None);
    let mut unfinished = Vec::new();
    let scan = journal.try_for_each_startup_run_bounded(
        NonZeroUsize::new(max_rows_per_run).unwrap_or(NonZeroUsize::MIN),
        NonZeroUsize::new(RUN_ENCODED_BYTE_LIMIT).unwrap_or(NonZeroUsize::MIN),
        |found| {
            let seen = match found.state {
                StartupRunState::Live => &mut live,
                _ => &mut others,
            };
            *seen = shared_policy(*seen, found.admission.map(|admission| admission.policy));
            if !matches!(found.state, StartupRunState::Over) {
                unfinished.push(found);
            }
            Ok::<(), std::convert::Infallible>(())
        },
    );
    match scan {
        Ok(()) => Ok(StoredRuns {
            policy: live.or(others).unwrap_or(RuntimePolicy::Strict),
            unfinished,
        }),
        Err(StartupDiscoveryError::Storage(error)) => Err(error),
        Err(StartupDiscoveryError::Visitor(never)) => match never {},
    }
}

fn shared_policy(
    one: Option<RuntimePolicy>,
    other: Option<RuntimePolicy>,
) -> Option<RuntimePolicy> {
    match (one, other) {
        (Some(one), Some(other)) if one != other => Some(RuntimePolicy::Strict),
        (one, other) => one.or(other),
    }
}

#[cfg(test)]
pub(super) fn recover_stored_runs(
    service: &IpcJournalService,
    runtime: &mut vb_runtime::runtime::Runtime,
    stored: StoredRuns,
) -> Result<StartupReport, RuntimeError> {
    recover_configured(service, runtime, stored, Default::default())
}

pub(super) fn recover_configured(
    service: &IpcJournalService,
    runtime: &mut vb_runtime::runtime::Runtime,
    stored: StoredRuns,
    config: crate::checkpoint_config::CheckpointConfig,
) -> Result<StartupReport, RuntimeError> {
    let mut report = StartupReport {
        checkpoints: checkpoints::Checkpoints::new(config),
        ..StartupReport::default()
    };
    let mut names = AvailableNames::default();
    let mut recovery = Recovery {
        service,
        runtime,
        names: &mut names,
    };
    for found in stored.unfinished {
        recovery.recover_found(found, &mut report)?;
    }
    report.waiting.watch(recovery.runtime.occupancy());
    report.available_names = names;
    Ok(report)
}

/// Both halves of a start, for tests that bring their own runtime.
#[cfg(test)]
pub(super) fn recover_startup(
    service: &IpcJournalService,
    runtime: &mut vb_runtime::runtime::Runtime,
    max_rows_per_run: usize,
) -> Result<StartupReport, RuntimeError> {
    let stored = find_stored_runs(&service.journal, max_rows_per_run)?;
    recover_stored_runs(service, runtime, stored)
}

impl Recovery<'_> {
    fn recover_found(
        &mut self,
        found: StartupRun,
        report: &mut StartupReport,
    ) -> Result<(), RuntimeError> {
        let run = found.run;
        let reason = match found.state {
            StartupRunState::Over => return Ok(()),
            StartupRunState::Live | StartupRunState::NeverAdmitted => {
                let artifact = found.admission.map(|admission| admission.artifact);
                return self.recover_one(StoredRun { run, artifact }, report);
            }
            StartupRunState::Damaged(error) => format!("a stored row cannot be read: {error}"),
            StartupRunState::TooLarge {
                rows,
                encoded_bytes,
            } => format!("{rows} rows with {encoded_bytes} bytes are more than one run may have"),
        };
        report.set_aside(run, RuntimeError::Recovery { error: reason });
        Ok(())
    }

    /// Only a store or engine failure stops recovery of other runs.
    pub(super) fn recover_one(
        &mut self,
        stored: StoredRun,
        report: &mut StartupReport,
    ) -> Result<(), RuntimeError> {
        let result = self.try_recover(stored, &mut report.checkpoints);
        // What the run wrote is durable before the next run needs the queue.
        self.service.flush_startup_journal()?;
        let can_wait = report.waiting.len() < WAITING_RUN_LIMIT;
        match (startup_policy::next(classify(&result), can_wait), result) {
            (StartupStep::Stop, result) => return result,
            (StartupStep::FailRun, _) => {
                fail_expired(self.service, stored.run)?;
                report.expired.push(stored.run);
            }
            (StartupStep::Wait, Err(reason)) => {
                self.runtime
                    .register_waiting_run(stored.run, reason.to_string())?;
                report.waiting.push(stored);
            }
            (StartupStep::Wait, Ok(())) => {
                return Err(RuntimeError::UnsupportedOperation {
                    operation: "waiting_without_capacity_error",
                });
            }
            (StartupStep::SetAside, Err(reason)) => report.set_aside(stored.run, reason),
            (StartupStep::Next | StartupStep::SetAside, _) => {}
        }
        Ok(())
    }

    fn try_recover(
        &mut self,
        stored: StoredRun,
        checkpoints: &mut checkpoints::Checkpoints,
    ) -> Result<(), RuntimeError> {
        if !self.runtime.has_place_for(stored.run)? {
            return Err(RuntimeError::ActiveRunCapacityExceeded {
                capacity: self.runtime.occupancy().runs,
            });
        }
        if let Some(artifact) = stored.artifact {
            let journal = Arc::clone(&self.service.journal);
            self.names.install_stored(self.runtime, journal, artifact);
        }
        checkpoints.recover(self.runtime, stored.run)
    }

    /// Tries to give one waiting run a place. The serve loop calls this every turn.
    pub(super) fn recover_waiting(
        &mut self,
        report: &mut StartupReport,
    ) -> Result<(), RuntimeError> {
        report.waiting.watch(self.runtime.occupancy());
        let Some(run) = report.waiting.next_run() else {
            return Ok(());
        };
        if !self.runtime.has_place_for(run)? {
            return Ok(());
        }
        match report.waiting.take_next() {
            Some(stored) => {
                self.runtime.remove_set_aside_run(stored.run);
                self.recover_one(stored, report)
            }
            None => Ok(()),
        }
    }
}

fn classify(result: &Result<(), RuntimeError>) -> RunOutcome {
    let Err(error) = result else {
        return RunOutcome::Resumed;
    };
    if let RuntimeError::RecoveryCannotResume { reason } = error {
        return match reason.as_str() {
            "terminal_state" => RunOutcome::AlreadyTerminal,
            "run_lifetime_expired" => RunOutcome::Expired,
            _ => RunOutcome::Refused,
        };
    }
    match error.recovery_fault() {
        RecoveryFault::Run => RunOutcome::Refused,
        RecoveryFault::Capacity => RunOutcome::NoPlace,
        RecoveryFault::Engine => RunOutcome::Broken,
    }
}

/// Ends an overdue run the way a running server would have.
fn fail_expired(service: &IpcJournalService, run: RunId) -> Result<(), RuntimeError> {
    let events = service.journal.events_for_run_full(run)?;
    let last = events.last().ok_or(RuntimeError::RunNotFound)?;
    let seq = last
        .seq()
        .get()
        .checked_add(1)
        .map(vb_storage::EventSeq::new)
        .ok_or(vb_storage::JournalError::SequenceOverflow)?;
    service
        .journal
        .append_strict(&vb_storage::JournalEvent::RunFailedEvent {
            run,
            seq,
            attempt: vb_runtime::recovery::current_run_attempt(&events),
        })?;
    Ok(())
}
