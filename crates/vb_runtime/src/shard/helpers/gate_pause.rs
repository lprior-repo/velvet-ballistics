#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Where a run stands when somebody opens a gate for it.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Standing {
    /// It may be driven on.
    Ready,
    /// It rests and can be resumed.
    Resting,
    Other,
}

/// The action that a run waits for, seen from the gate.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pending {
    Nothing,
    /// The very action that the gate guards.
    ThisAction,
    OtherAction,
}

/// Whether a gate may stop the run. A plain gate stops a run that would go on
/// and waits for nothing. A bound gate may also guard the action that the run
/// already waits for. A run that waits for a time or an answer takes no gate.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (!waits_for_time && !asks && ((standing is Ready && pending is Nothing)
        || (bound && standing is Resting && pending is ThisAction))),
))]
pub(crate) const fn may_open(
    bound: bool,
    standing: Standing,
    pending: Pending,
    waits_for_time: bool,
    asks: bool,
) -> bool {
    if waits_for_time || asks {
        return false;
    }
    match (standing, pending) {
        (Standing::Ready, Pending::Nothing) => true,
        (Standing::Resting, Pending::ThisAction) => bound,
        _ => false,
    }
}

/// An open bound gate and the pending action of its run, as the journal has them.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Guard {
    pub(crate) opened_at: u64,
    pub(crate) scheduled_at: u64,
    pub(crate) same_run: bool,
    pub(crate) same_action: bool,
    pub(crate) attempt: u16,
    pub(crate) run_attempt: u16,
}

/// Whether the gate was opened for this action of this run attempt.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (guard.opened_at > guard.scheduled_at && guard.same_run && guard.same_action
        && guard.attempt == guard.run_attempt),
))]
pub(crate) const fn guards(guard: Guard) -> bool {
    guard.opened_at > guard.scheduled_at
        && guard.same_run
        && guard.same_action
        && guard.attempt == guard.run_attempt
}

/// What a recovered run waited for.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Boundary {
    Nothing,
    Action,
    TimeOrAnswer,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Restore {
    Allowed,
    /// The gates do not fit what the run waited for.
    OtherWait,
    /// Plain and bound gates were open together.
    Mixed,
}

/// Whether the open gates of a stopped run may be opened again. `all_guard`
/// says that each bound gate guards the action that the run waits for.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out is Allowed <==> !(plain && bound) && (boundary is Nothing
        || (boundary is Action && !plain && all_guard)),
    out is Mixed ==> plain && bound,
))]
pub(crate) const fn may_restore(
    boundary: Boundary,
    plain: bool,
    bound: bool,
    all_guard: bool,
) -> Restore {
    let fits = match boundary {
        Boundary::Nothing => true,
        Boundary::Action => !plain && all_guard,
        Boundary::TimeOrAnswer => false,
    };
    if !fits {
        Restore::OtherWait
    } else if plain && bound {
        Restore::Mixed
    } else {
        Restore::Allowed
    }
}
