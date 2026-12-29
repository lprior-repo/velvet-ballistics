#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// What the listener does after one `accept` call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum AcceptStep {
    Continue,
    /// The line is empty; the next readiness event restarts accepting.
    Listen,
    /// The turn used up its calls. Edge-triggered readiness will not repeat for
    /// whoever is still in line, so come back at once.
    Soon,
    /// The connection could not be taken now. Come back next turn, without
    /// spinning.
    Later,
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

/// `last` says that this turn may not call `accept` again.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out == AcceptStep::Listen) == (outcome == AcceptOutcome::WouldBlock),
    (out == AcceptStep::Later) == (outcome == AcceptOutcome::Failed),
    (out == AcceptStep::Stop) == (outcome == AcceptOutcome::Broken),
    out == AcceptStep::Soon ==> last,
    out == AcceptStep::Continue ==> !last,
))]
pub(super) const fn next(outcome: AcceptOutcome, last: bool) -> AcceptStep {
    match outcome {
        AcceptOutcome::Accepted | AcceptOutcome::Interrupted => {
            if last {
                AcceptStep::Soon
            } else {
                AcceptStep::Continue
            }
        }
        AcceptOutcome::WouldBlock => AcceptStep::Listen,
        AcceptOutcome::Failed => AcceptStep::Later,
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
            let [outcome, last, step] = line.split('|').collect::<Vec<_>>()[..] else {
                return Err(line.into());
            };
            let outcome = match outcome {
                "Accepted" => AcceptOutcome::Accepted,
                "WouldBlock" => AcceptOutcome::WouldBlock,
                "Interrupted" => AcceptOutcome::Interrupted,
                "Failed" => AcceptOutcome::Failed,
                "Broken" => AcceptOutcome::Broken,
                other => return Err(other.into()),
            };
            let expected = match step {
                "Continue" => AcceptStep::Continue,
                "Listen" => AcceptStep::Listen,
                "Soon" => AcceptStep::Soon,
                "Later" => AcceptStep::Later,
                "Stop" => AcceptStep::Stop,
                other => return Err(other.into()),
            };
            check_assert_eq!(next(outcome, last == "1"), expected, "{line}");
            crate::server::reactor::admission_replay::accept_edge(outcome, last == "1", expected)?;
            rows += 1;
        }
        check_assert_eq!(rows, 10);
        Ok(())
    }
}
