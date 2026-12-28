#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// What the rows behind the latest action failure say about a retry without a delay.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[cfg_attr(not(verus_keep_ghost), derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Decision {
    /// No row behind the failure has moved the run.
    Open,
    /// The failed step starts again. The next row must be its next attempt.
    Restarted,
    Taken,
    Missing,
}

/// A row behind the failure.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Row {
    /// It leaves the run where it stood.
    Bystander,
    /// The run failed in the attempt of the ticket.
    RunFailed,
    /// The handler of the failed step started in that attempt.
    HandlerStarted,
    /// The failed step itself did.
    StepRestarted,
    /// The next attempt of the action that failed.
    NextAttempt,
    Other,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (match (at, row) {
        (Decision::Taken, _) => Decision::Taken,
        (Decision::Missing, _) => Decision::Missing,
        (_, Row::Bystander) => at,
        (Decision::Open, Row::RunFailed) => Decision::Taken,
        (Decision::Open, Row::HandlerStarted) => Decision::Taken,
        (Decision::Open, Row::StepRestarted) => Decision::Restarted,
        (Decision::Restarted, Row::NextAttempt) => Decision::Taken,
        _ => Decision::Missing,
    }),
))]
pub(super) const fn after(at: Decision, row: Row) -> Decision {
    match (at, row) {
        (Decision::Taken | Decision::Missing, _) | (_, Row::Bystander) => at,
        (Decision::Open, Row::RunFailed | Row::HandlerStarted)
        | (Decision::Restarted, Row::NextAttempt) => Decision::Taken,
        (Decision::Open, Row::StepRestarted) => Decision::Restarted,
        (Decision::Open | Decision::Restarted, _) => Decision::Missing,
    }
}

/// A journal that ends before the decision owes it.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (at is Taken)))]
pub(super) const fn is_taken(at: Decision) -> bool {
    matches!(at, Decision::Taken)
}
