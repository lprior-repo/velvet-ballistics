use super::*;
use crate::run_compiled_runtime::secret_presence::AvailableNames;
use startup_policy::{RunOutcome, StartupStep};
use vb_runtime::RuntimeError;
use vb_storage::journal::startup_discovery::StartupDiscoveryError;

#[path = "startup_policy.rs"]
mod startup_policy;

pub(super) const STARTUP_ENCODED_BYTE_SCAN_LIMIT: usize = 67_108_864;

/// A run left in the journal exactly as it was because it cannot be resumed.
#[derive(Debug)]
pub(super) struct SetAsideRun {
    pub(super) run: vb_core::RunId,
    pub(super) reason: RuntimeError,
}

#[derive(Default)]
pub(super) struct StartupReport {
    pub(super) available_names: AvailableNames,
    pub(super) set_aside: Vec<SetAsideRun>,
    pub(super) expired: Vec<vb_core::RunId>,
}

pub(super) fn recover_startup(
    service: &IpcJournalService,
    runtime: &mut vb_runtime::runtime::Runtime,
    max_rows: usize,
) -> Result<StartupReport, StartupDiscoveryError<RuntimeError>> {
    let mut report = StartupReport::default();
    let limit = NonZeroUsize::new(max_rows).ok_or(StartupDiscoveryError::InvalidLimit)?;
    service.journal.try_for_each_startup_run_bounded(
        limit,
        NonZeroUsize::new(STARTUP_ENCODED_BYTE_SCAN_LIMIT)
            .ok_or(StartupDiscoveryError::InvalidLimit)?,
        |run| recover_one(service, runtime, run, &mut report),
    )?;
    Ok(report)
}

fn recover_one(
    service: &IpcJournalService,
    runtime: &mut vb_runtime::runtime::Runtime,
    run: vb_core::RunId,
    report: &mut StartupReport,
) -> Result<(), RuntimeError> {
    let before = service.journal.events_for_run_full(run)?;
    if let Some(admission) = vb_runtime::recovery::hydrate_run_admission_from_events(&before) {
        report.available_names.install_stored(
            runtime,
            Arc::clone(&service.journal),
            admission.artifact_digest(),
        );
    }
    let result = resume_one(service, runtime, run);
    let outcome = classify(&result);
    let unchanged = match outcome {
        RunOutcome::Expired | RunOutcome::Refused => {
            !holds(runtime, run)? && service.journal.events_for_run_full(run)? == before
        }
        RunOutcome::Resumed | RunOutcome::AlreadyTerminal | RunOutcome::Broken => false,
    };
    match (startup_policy::next(outcome, unchanged), result) {
        (StartupStep::Next, _) => Ok(()),
        (StartupStep::FailRun, _) => {
            fail_expired(service, run, &before)?;
            report.expired.push(run);
            Ok(())
        }
        (StartupStep::SetAside, Err(reason)) => {
            report.set_aside.push(SetAsideRun { run, reason });
            Ok(())
        }
        (StartupStep::SetAside | StartupStep::Stop, result) => result,
    }
}

/// A refused run that the engine still holds was only half refused.
fn holds(
    runtime: &vb_runtime::runtime::Runtime,
    run: vb_core::RunId,
) -> Result<bool, RuntimeError> {
    Ok(matches!(
        runtime.snapshot_run(run, 0)?,
        vb_runtime::shard::InspectResponse::Found(_)
    ))
}

fn resume_one(
    service: &IpcJournalService,
    runtime: &mut vb_runtime::runtime::Runtime,
    run: vb_core::RunId,
) -> Result<(), RuntimeError> {
    runtime.recover_and_resume(run)?;
    if !runtime.tick_all()? {
        return Err(RuntimeError::ShutdownInProgress);
    }
    service.flush_startup_journal()
}

fn classify(result: &Result<(), RuntimeError>) -> RunOutcome {
    match result {
        Ok(()) => RunOutcome::Resumed,
        Err(RuntimeError::RecoveryCannotResume { reason }) => match reason.as_str() {
            "terminal_state" => RunOutcome::AlreadyTerminal,
            "run_lifetime_expired" => RunOutcome::Expired,
            _ => RunOutcome::Refused,
        },
        Err(error) if error.is_run_recovery_refusal() => RunOutcome::Refused,
        Err(_) => RunOutcome::Broken,
    }
}

/// Ends an overdue run the way a running server would have.
fn fail_expired(
    service: &IpcJournalService,
    run: vb_core::RunId,
    events: &[vb_storage::JournalEvent],
) -> Result<(), RuntimeError> {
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
            attempt: velvet_ballistics::lifecycle::current_attempt(events),
        })?;
    Ok(())
}
