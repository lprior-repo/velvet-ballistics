#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// What recovering one stored run came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum RunOutcome {
    Resumed,
    AlreadyTerminal,
    /// The run outlived its budget while no server was running.
    Expired,
    /// This run cannot be resumed. It says nothing about any other run.
    Refused,
    /// The run is sound, but the engine is full.
    NoPlace,
    /// The store cannot be read or written, whichever run is asked for.
    Broken,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum StartupStep {
    Next,
    FailRun,
    SetAside,
    /// Keep the run in the waiting list until a place frees.
    Wait,
    Stop,
}

/// Only a broken store stops the server. Every other outcome concerns one run.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out == StartupStep::Stop) == (outcome == RunOutcome::Broken),
    (out == StartupStep::Next) == (outcome == RunOutcome::Resumed || outcome == RunOutcome::AlreadyTerminal),
    (out == StartupStep::FailRun) == (outcome == RunOutcome::Expired),
    (out == StartupStep::Wait) == (outcome == RunOutcome::NoPlace && can_wait),
    (out == StartupStep::SetAside) == (outcome == RunOutcome::Refused
        || (outcome == RunOutcome::NoPlace && !can_wait)),
))]
pub(super) const fn next(outcome: RunOutcome, can_wait: bool) -> StartupStep {
    match outcome {
        RunOutcome::Resumed | RunOutcome::AlreadyTerminal => StartupStep::Next,
        RunOutcome::Expired => StartupStep::FailRun,
        RunOutcome::NoPlace if can_wait => StartupStep::Wait,
        RunOutcome::Refused | RunOutcome::NoPlace => StartupStep::SetAside,
        RunOutcome::Broken => StartupStep::Stop,
    }
}

#[cfg(test)]
#[path = "startup_policy/journal.rs"]
mod journal;

#[cfg(test)]
mod tests {
    use super::{RunOutcome, StartupStep, next};

    type Check<T> = Result<T, Box<dyn std::error::Error>>;

    fn parse_outcome(outcome: &str) -> Check<RunOutcome> {
        Ok(match outcome {
            "Resumed" => RunOutcome::Resumed,
            "AlreadyTerminal" => RunOutcome::AlreadyTerminal,
            "Expired" => RunOutcome::Expired,
            "Refused" => RunOutcome::Refused,
            "NoPlace" => RunOutcome::NoPlace,
            "Broken" => RunOutcome::Broken,
            other => return Err(other.into()),
        })
    }

    fn parse_step(step: &str) -> Check<StartupStep> {
        Ok(match step {
            "Next" => StartupStep::Next,
            "FailRun" => StartupStep::FailRun,
            "SetAside" => StartupStep::SetAside,
            "Wait" => StartupStep::Wait,
            "Stop" => StartupStep::Stop,
            other => return Err(other.into()),
        })
    }

    #[test]
    fn startup_decisions_match_the_tlc_rows() -> Result<(), Box<dyn std::error::Error>> {
        let mut rows = Vec::new();
        for line in include_str!("../../tests/fixtures/startup_isolation.txt").lines() {
            let [outcome, room, step]: [&str; 3] = line
                .split('|')
                .collect::<Vec<_>>()
                .try_into()
                .map_err(|_| line)?;
            let outcome = parse_outcome(outcome)?;
            let expected = parse_step(step)?;
            let can_wait = match room {
                "Room" => true,
                "Full" => false,
                other => return Err(other.into()),
            };
            if next(outcome, can_wait) != expected {
                return Err(line.into());
            }
            rows.push((outcome, can_wait, expected));
        }
        check_assert_eq!(rows.len(), 12);
        super::journal::replay(&rows)
    }
}
