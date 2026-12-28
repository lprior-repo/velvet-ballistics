#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// A row behind the failure of an action, as the question sees it whether the action is
/// tried again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Row {
    /// The timer of the next attempt.
    Timer,
    /// The failed step starts again.
    Start,
    Other,
}

/// The rows behind a failure that wait for the answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Held {
    Nothing,
    Start,
    Timer,
    TimerAndOne,
    TimerAndTwo,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Next {
    Wait(Held),
    /// The rows held and this one answer it.
    Decide,
}

/// What a journal that ends behind a failure says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum End {
    NoRetry,
    /// The run waits for the timer.
    TimerOpen,
    TicketMissing,
    ResolutionCut,
}

/// A retry at once shows in the start of the step and the ticket behind it, a later one in
/// its timer, the start, the end of the wait and the ticket. Any other row says no.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (match (held, row) {
        (Held::Nothing, Row::Timer) => Next::Wait(Held::Timer),
        (Held::Nothing, Row::Start) => Next::Wait(Held::Start),
        (Held::Timer, _) => Next::Wait(Held::TimerAndOne),
        (Held::TimerAndOne, _) => Next::Wait(Held::TimerAndTwo),
        _ => Next::Decide,
    }),
))]
pub(super) const fn after(held: Held, row: Row) -> Next {
    match (held, row) {
        (Held::Nothing, Row::Timer) => Next::Wait(Held::Timer),
        (Held::Nothing, Row::Start) => Next::Wait(Held::Start),
        (Held::Timer, _) => Next::Wait(Held::TimerAndOne),
        (Held::TimerAndOne, _) => Next::Wait(Held::TimerAndTwo),
        (Held::Nothing, Row::Other) | (Held::Start | Held::TimerAndTwo, _) => Next::Decide,
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (match held {
        Held::Nothing => End::NoRetry,
        Held::Start => End::TicketMissing,
        Held::Timer => End::TimerOpen,
        _ => End::ResolutionCut,
    }),
))]
pub(super) const fn at_end(held: Held) -> End {
    match held {
        Held::Nothing => End::NoRetry,
        Held::Start => End::TicketMissing,
        Held::Timer => End::TimerOpen,
        Held::TimerAndOne | Held::TimerAndTwo => End::ResolutionCut,
    }
}

/// A row behind the failure of a later attempt that is not tried again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Follower {
    /// It leaves the run where it stood.
    Bystander,
    RunFailed {
        same_attempt: bool,
    },
    Started {
        same_attempt: bool,
        handler: bool,
    },
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Outcome {
    Owed,
    Settled,
    Missing,
}

/// The first row that moves the run on must fail it or start the handler.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (match follower {
        Follower::Bystander => Outcome::Owed,
        Follower::RunFailed { same_attempt: true } => Outcome::Settled,
        Follower::Started { same_attempt: true, handler: true } => Outcome::Settled,
        _ => Outcome::Missing,
    }),
))]
pub(super) const fn outcome(follower: Follower) -> Outcome {
    match follower {
        Follower::Bystander => Outcome::Owed,
        Follower::RunFailed { same_attempt: true }
        | Follower::Started {
            same_attempt: true,
            handler: true,
        } => Outcome::Settled,
        Follower::RunFailed { .. } | Follower::Started { .. } | Follower::Other => Outcome::Missing,
    }
}

/// The server died before the handler wrote its first row.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if has_handler && no_retry_left { Outcome::Settled } else { Outcome::Missing }),
))]
pub(super) const fn outcome_at_end(has_handler: bool, no_retry_left: bool) -> Outcome {
    if has_handler && no_retry_left {
        Outcome::Settled
    } else {
        Outcome::Missing
    }
}
