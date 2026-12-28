#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// The newest attempt of the run, the newest one that a row ended, and the attempt of a
/// question that expired in the last row.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[cfg_attr(not(verus_keep_ghost), derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Ending {
    pub(super) attempt: u16,
    pub(super) ended: Option<u16>,
    pub(super) expired: Option<u16>,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Row {
    /// The run ended in this attempt.
    Ended(u16),
    /// A question of this attempt expired.
    Expired(u16),
    /// Any other row, with the attempt of the run that it carries.
    Carries(Option<u16>),
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (Ending { attempt: 1, ended: None, expired: None }),
))]
pub(super) const fn first() -> Ending {
    Ending {
        attempt: 1,
        ended: None,
        expired: None,
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if left >= right { left } else { right }),
))]
const fn newer(left: u16, right: u16) -> u16 {
    if left >= right { left } else { right }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out.attempt >= at.attempt,
    row matches Row::Ended(n) ==> out.attempt == (if n > at.attempt { n } else { at.attempt })
        && out.ended == (match at.ended { Some(m) if m > n => Some(m), _ => Some(n) })
        && out.expired is None,
    row matches Row::Expired(n) ==> out.attempt == (if n > at.attempt { n } else { at.attempt })
        && out.ended == at.ended && out.expired == Some(n),
    row matches Row::Carries(Some(n)) ==> out == (Ending {
        attempt: if n > at.attempt { n } else { at.attempt }, ended: at.ended, expired: None }),
    row matches Row::Carries(None) ==> out == (Ending { expired: None, ..at }),
))]
pub(super) const fn after(at: Ending, row: Row) -> Ending {
    match row {
        Row::Ended(attempt) => Ending {
            attempt: newer(at.attempt, attempt),
            ended: Some(match at.ended {
                Some(ended) => newer(ended, attempt),
                None => attempt,
            }),
            expired: None,
        },
        Row::Expired(attempt) => Ending {
            attempt: newer(at.attempt, attempt),
            ended: at.ended,
            expired: Some(attempt),
        },
        Row::Carries(Some(attempt)) => Ending {
            attempt: newer(at.attempt, attempt),
            ended: at.ended,
            expired: None,
        },
        Row::Carries(None) => Ending {
            expired: None,
            ..at
        },
    }
}

/// The run is over when a row ended its newest attempt, or a question of that attempt
/// expired in the last row.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (at.ended == Some(at.attempt) || at.expired == Some(at.attempt)),
))]
pub(super) const fn is_over(at: Ending) -> bool {
    let ended = match at.ended {
        Some(attempt) => attempt == at.attempt,
        None => false,
    };
    let expired = match at.expired {
        Some(attempt) => attempt == at.attempt,
        None => false,
    };
    ended || expired
}
