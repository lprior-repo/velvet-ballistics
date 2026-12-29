const CALLS: [&str; 1] = ["startup_policy::next"];

#[path = "crates/velvet_ballistics/src/ipc_serve/startup.rs"]
mod startup {
impl Recovery<'_> {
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

}
}

#[path = "crates/velvet_ballistics/src/ipc_serve/startup.rs"]
mod startup {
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

}
