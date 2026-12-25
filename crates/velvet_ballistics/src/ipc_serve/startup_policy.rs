#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// What recovering one run at startup came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum RunOutcome {
    Resumed,
    AlreadyTerminal,
    /// The run outlived its budget while no server was running.
    Expired,
    /// This run cannot be resumed; the engine and the journal are sound.
    Refused,
    /// Storage or engine state can no longer be trusted.
    Broken,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum StartupStep {
    Next,
    FailRun,
    SetAside,
    Stop,
}

/// One run may never keep every other run from being served, and a run whose
/// history changed during a refusal is not a refusal.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out == StartupStep::Next) == (outcome == RunOutcome::Resumed || outcome == RunOutcome::AlreadyTerminal),
    (out == StartupStep::FailRun) == (outcome == RunOutcome::Expired && history_unchanged),
    (out == StartupStep::SetAside) == (outcome == RunOutcome::Refused && history_unchanged),
    (out == StartupStep::Stop) == (outcome == RunOutcome::Broken
        || (!history_unchanged && (outcome == RunOutcome::Expired || outcome == RunOutcome::Refused))),
))]
pub(super) const fn next(outcome: RunOutcome, history_unchanged: bool) -> StartupStep {
    match outcome {
        RunOutcome::Resumed | RunOutcome::AlreadyTerminal => StartupStep::Next,
        RunOutcome::Expired if history_unchanged => StartupStep::FailRun,
        RunOutcome::Refused if history_unchanged => StartupStep::SetAside,
        RunOutcome::Expired | RunOutcome::Refused | RunOutcome::Broken => StartupStep::Stop,
    }
}

#[cfg(test)]
mod tests {
    use super::{RunOutcome, StartupStep, next};

    #[test]
    fn startup_decisions_match_the_tlc_rows() -> Result<(), Box<dyn std::error::Error>> {
        let mut rows = 0;
        for line in include_str!("../../tests/fixtures/startup_isolation.txt").lines() {
            let [outcome, history, step]: [&str; 3] = line
                .split('|')
                .collect::<Vec<_>>()
                .try_into()
                .map_err(|_| line)?;
            let outcome = match outcome {
                "Resumed" => RunOutcome::Resumed,
                "AlreadyTerminal" => RunOutcome::AlreadyTerminal,
                "Expired" => RunOutcome::Expired,
                "Refused" => RunOutcome::Refused,
                "Broken" => RunOutcome::Broken,
                other => return Err(other.into()),
            };
            let expected = match step {
                "Next" => StartupStep::Next,
                "FailRun" => StartupStep::FailRun,
                "SetAside" => StartupStep::SetAside,
                "Stop" => StartupStep::Stop,
                other => return Err(other.into()),
            };
            if next(outcome, history == "Unchanged") != expected {
                return Err(line.into());
            }
            rows += 1;
        }
        (rows == 7).then_some(()).ok_or_else(|| "row count".into())
    }
}
