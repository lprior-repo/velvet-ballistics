#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// What the tracker already holds for an action, next to the row it reads now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Held {
    Nothing,
    Same,
    Other,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (match held { None => Held::Nothing, Some(true) => Held::Same, Some(false) => Held::Other }),
))]
pub(super) const fn compare(held: Option<bool>) -> Held {
    match held {
        None => Held::Nothing,
        Some(true) => Held::Same,
        Some(false) => Held::Other,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Verdict {
    /// New: record it.
    Apply,
    /// Recorded before, unchanged: do nothing.
    Duplicate,
    /// The action is over; doing it again could repeat its effect.
    Blocked,
    /// It contradicts the schedule that it belongs to.
    WrongSchedule,
    /// It contradicts the row of the same kind that is already held.
    Diverged,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if resolved { Verdict::Blocked } else { match held {
        Held::Nothing => Verdict::Apply,
        Held::Same => Verdict::Duplicate,
        Held::Other => Verdict::Diverged,
    } }),
))]
pub(super) const fn schedule(resolved: bool, held: Held) -> Verdict {
    match held {
        _ if resolved => Verdict::Blocked,
        Held::Nothing => Verdict::Apply,
        Held::Same => Verdict::Duplicate,
        Held::Other => Verdict::Diverged,
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if schedule == Held::Other { Verdict::WrongSchedule } else { match completion {
        Held::Same => Verdict::Duplicate,
        Held::Other => Verdict::Diverged,
        Held::Nothing => if resolved { Verdict::Blocked } else { Verdict::Apply },
    } }),
))]
pub(super) const fn complete(schedule: Held, completion: Held, resolved: bool) -> Verdict {
    match (schedule, completion) {
        (Held::Other, _) => Verdict::WrongSchedule,
        (_, Held::Same) => Verdict::Duplicate,
        (_, Held::Other) => Verdict::Diverged,
        (_, Held::Nothing) if resolved => Verdict::Blocked,
        (_, Held::Nothing) => Verdict::Apply,
    }
}

/// A retry is granted once, for the ticket that failed and for no other.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (failed && !completed && schedule == Held::Same && !granted),
))]
pub(super) const fn may_grant_retry(
    failed: bool,
    completed: bool,
    schedule: Held,
    granted: bool,
) -> bool {
    failed && !completed && matches!(schedule, Held::Same) && !granted
}
