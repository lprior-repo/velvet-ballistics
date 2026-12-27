#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Where a history stands inside its current run attempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) enum Phase {
    /// Rows of the current attempt may follow.
    Open,
    /// The attempt failed. Only a retry checkpoint may follow.
    Failed,
    /// A proven checkpoint allows the next attempt to start.
    Granted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) struct Attempt {
    pub(crate) current: u16,
    pub(crate) phase: Phase,
}

/// What a rewind does with the state of one step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) enum Rewound {
    Keep,
    Reopen,
    Refuse,
}

/// The attempt after a step starts in `attempt`.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == match state.phase {
        Phase::Open => if attempt == state.current { Some(state) } else { None },
        Phase::Failed => None,
        Phase::Granted => if attempt == state.current + 1 {
            Some(Attempt { current: attempt, phase: Phase::Open })
        } else {
            None
        },
    },
))]
pub(crate) const fn start(state: Attempt, attempt: u16) -> Option<Attempt> {
    match state.phase {
        Phase::Open if attempt == state.current => Some(state),
        Phase::Granted
            if state.current < u16::MAX && attempt == state.current.saturating_add(1) =>
        {
            Some(Attempt {
                current: attempt,
                phase: Phase::Open,
            })
        }
        _ => None,
    }
}

/// The attempt after the run fails in `attempt`.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if state.phase == Phase::Open && attempt == state.current {
        Some(Attempt { current: state.current, phase: Phase::Failed })
    } else {
        None
    }),
))]
pub(crate) const fn fail(state: Attempt, attempt: u16) -> Option<Attempt> {
    match state.phase {
        Phase::Open if attempt == state.current => Some(Attempt {
            current: state.current,
            phase: Phase::Failed,
        }),
        _ => None,
    }
}

/// The attempt after a retry checkpoint for `attempt`. It must follow the
/// failure it retries, with no work in flight, and hold the replayed state.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if state.phase == Phase::Failed && attempt == state.current + 1 && !in_flight && proven {
        Some(Attempt { current: state.current, phase: Phase::Granted })
    } else {
        None
    }),
))]
pub(crate) const fn grant(
    state: Attempt,
    attempt: u16,
    in_flight: bool,
    proven: bool,
) -> Option<Attempt> {
    match state.phase {
        Phase::Failed
            if state.current < u16::MAX
                && attempt == state.current.saturating_add(1)
                && !in_flight
                && proven =>
        {
            Some(Attempt {
                current: state.current,
                phase: Phase::Granted,
            })
        }
        _ => None,
    }
}

/// Steps charged at a rewind. An ask is charged when it suspends, so the ask
/// that expired and is asked again is taken back.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if expired_ask && executed > 0 { (executed - 1) as u64 } else { executed }),
))]
pub(crate) const fn rewound_charge(executed: u64, expired_ask: bool) -> u64 {
    if expired_ask {
        executed.saturating_sub(1)
    } else {
        executed
    }
}

/// Only the retried step reopens, and only if it is the one that failed.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if !retried { Rewound::Keep } else if failed { Rewound::Reopen } else { Rewound::Refuse }),
))]
pub(crate) const fn rewound(retried: bool, failed: bool) -> Rewound {
    match (retried, failed) {
        (false, _) => Rewound::Keep,
        (true, true) => Rewound::Reopen,
        (true, false) => Rewound::Refuse,
    }
}
