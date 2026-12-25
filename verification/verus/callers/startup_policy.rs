const CALLS: [&str; 1] = ["startup_policy::next"];

#[path = "crates/velvet_ballistics/src/ipc_serve/startup.rs"]
mod startup {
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

}
