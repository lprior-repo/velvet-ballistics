#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// What a journal row says about the attempt of its run.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AttemptRow {
    /// The run failed on this attempt.
    Failed(u16),
    /// A checkpoint grants this attempt.
    Granted(u16),
    /// A step or a continuation runs on this attempt.
    Runs(u16),
    /// Any other row, with the attempt that it carries.
    Carries(Option<u16>),
}

/// The attempt a run is on, the attempt it may move to, and whether the row
/// before this one was the failure of the current attempt.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[cfg_attr(not(verus_keep_ghost), derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Attempt {
    pub(super) current: u16,
    pub(super) granted: Option<u16>,
    pub(super) just_failed: bool,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (Attempt { current: 1, granted: None, just_failed: false }),
))]
pub(super) const fn first() -> Attempt {
    Attempt {
        current: 1,
        granted: None,
        just_failed: false,
    }
}

/// The state after one more row, or nothing when the row is not allowed. The
/// attempt rises only by one, and only through a failure of the run and the
/// checkpoint right after it.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (match row {
        AttemptRow::Failed(n) => if n == at.current {
            Some(Attempt { just_failed: true, ..at })
        } else { None },
        AttemptRow::Granted(n) => if at.just_failed && at.granted is None && n == at.current + 1 {
            Some(Attempt { current: at.current, granted: Some(n), just_failed: false })
        } else { None },
        AttemptRow::Runs(n) => if n == at.current {
            Some(Attempt { just_failed: false, ..at })
        } else if at.granted == Some(n) {
            Some(Attempt { current: n, granted: None, just_failed: false })
        } else { None },
        AttemptRow::Carries(n) => if n is None || n == Some(at.current) {
            Some(Attempt { just_failed: false, ..at })
        } else { None },
    }),
))]
pub(super) const fn follow(at: Attempt, row: AttemptRow) -> Option<Attempt> {
    match row {
        AttemptRow::Failed(attempt) if attempt == at.current => Some(Attempt {
            just_failed: true,
            ..at
        }),
        AttemptRow::Granted(attempt) => grant(at, attempt),
        AttemptRow::Runs(attempt) => run_on(at, attempt),
        AttemptRow::Carries(None) => Some(settled(at)),
        AttemptRow::Carries(Some(attempt)) if attempt == at.current => Some(settled(at)),
        AttemptRow::Failed(_) | AttemptRow::Carries(Some(_)) => None,
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (Attempt { just_failed: false, ..at }),
))]
const fn settled(at: Attempt) -> Attempt {
    Attempt {
        just_failed: false,
        ..at
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if at.just_failed && at.granted is None && attempt == at.current + 1 {
        Some(Attempt { current: at.current, granted: Some(attempt), just_failed: false })
    } else { None }),
))]
const fn grant(at: Attempt, attempt: u16) -> Option<Attempt> {
    match (at.current.checked_add(1), at.granted) {
        (Some(next), None) if at.just_failed && attempt == next => Some(Attempt {
            current: at.current,
            granted: Some(attempt),
            just_failed: false,
        }),
        _ => None,
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if attempt == at.current { Some(Attempt { just_failed: false, ..at }) }
        else if at.granted == Some(attempt) {
            Some(Attempt { current: attempt, granted: None, just_failed: false })
        } else { None }),
))]
const fn run_on(at: Attempt, attempt: u16) -> Option<Attempt> {
    if attempt == at.current {
        return Some(settled(at));
    }
    match at.granted {
        Some(granted) if granted == attempt => Some(Attempt {
            current: attempt,
            granted: None,
            just_failed: false,
        }),
        _ => None,
    }
}

/// A journal that ends on a granted attempt that never ran has lost rows.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (at.granted is None)))]
pub(super) const fn complete(at: Attempt) -> bool {
    at.granted.is_none()
}
