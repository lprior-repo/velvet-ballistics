#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// What the listener does after one `accept` attempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum AcceptStep {
    Admit,
    /// Nothing is waiting; the next readiness event restarts accepting.
    Idle,
    Again,
    /// The connection could not be taken now. Try again next turn without
    /// spinning, because edge-triggered readiness will not repeat.
    Defer,
    /// The listener itself is unusable.
    Stop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum AcceptOutcome {
    Accepted,
    WouldBlock,
    Interrupted,
    Failed,
    Broken,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out == AcceptStep::Admit) == (outcome == AcceptOutcome::Accepted),
    (out == AcceptStep::Idle) == (outcome == AcceptOutcome::WouldBlock),
    (out == AcceptStep::Again) == (outcome == AcceptOutcome::Interrupted),
    (out == AcceptStep::Defer) == (outcome == AcceptOutcome::Failed),
    (out == AcceptStep::Stop) == (outcome == AcceptOutcome::Broken),
))]
pub(super) const fn next(outcome: AcceptOutcome) -> AcceptStep {
    match outcome {
        AcceptOutcome::Accepted => AcceptStep::Admit,
        AcceptOutcome::WouldBlock => AcceptStep::Idle,
        AcceptOutcome::Interrupted => AcceptStep::Again,
        AcceptOutcome::Failed => AcceptStep::Defer,
        AcceptOutcome::Broken => AcceptStep::Stop,
    }
}

#[cfg(test)]
mod tests {
    use super::{AcceptOutcome, AcceptStep, next};

    #[test]
    fn accept_decisions_match_the_tlc_rows() -> Result<(), Box<dyn std::error::Error>> {
        let mut rows = 0;
        for line in include_str!("../../tests/fixtures/listener_accept.txt").lines() {
            let (outcome, step) = line.split_once('|').ok_or(line)?;
            let outcome = match outcome {
                "Accepted" => AcceptOutcome::Accepted,
                "WouldBlock" => AcceptOutcome::WouldBlock,
                "Interrupted" => AcceptOutcome::Interrupted,
                "Failed" => AcceptOutcome::Failed,
                "Broken" => AcceptOutcome::Broken,
                other => return Err(other.into()),
            };
            let expected = match step {
                "Admit" => AcceptStep::Admit,
                "Idle" => AcceptStep::Idle,
                "Again" => AcceptStep::Again,
                "Defer" => AcceptStep::Defer,
                "Stop" => AcceptStep::Stop,
                other => return Err(other.into()),
            };
            if next(outcome) != expected {
                return Err(line.into());
            }
            rows += 1;
        }
        (rows == 5).then_some(()).ok_or_else(|| "row count".into())
    }
}
