#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// What a grant says about gates.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Authority {
    /// Its action needs no gate.
    Plain,
    /// It was given by the approval of a gate.
    Gate,
    Untrusted,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Check {
    /// The run must have no gate for the action.
    NoGate,
    /// The approval must be in the journal and fit the action.
    Approval,
    Refuse,
}

/// How a grant is checked before the action runs. `shown` says whether the
/// caller shows an approval.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out is NoGate <==> authority is Plain && !shown,
    out is Approval <==> authority is Gate && shown,
))]
pub(crate) const fn check_for(authority: Authority, shown: bool) -> Check {
    match (authority, shown) {
        (Authority::Plain, false) => Check::NoGate,
        (Authority::Gate, true) => Check::Approval,
        _ => Check::Refuse,
    }
}

/// Whether a search that stops at its second hit found exactly one row.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (first && !second)))]
pub(crate) const fn is_only(first: bool, second: bool) -> bool {
    first && !second
}

/// What a row before the opening does to the action that waits.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Effect {
    Schedules,
    /// The waiting action completed, failed or was abandoned.
    Settles,
    Nothing,
}

/// Whether the action waits after the row, or nothing when the rows schedule
/// it again while it waits.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (match effect {
        Effect::Schedules => if waits { None } else { Some(true) },
        Effect::Settles => Some(false),
        Effect::Nothing => Some(waits),
    }),
))]
pub(crate) const fn waits_after(waits: bool, effect: Effect) -> Option<bool> {
    match effect {
        Effect::Schedules if waits => None,
        Effect::Schedules => Some(true),
        Effect::Settles => Some(false),
        Effect::Nothing => Some(waits),
    }
}
