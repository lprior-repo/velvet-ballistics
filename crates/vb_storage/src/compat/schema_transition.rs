#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Transition {
    Same,
    Upgrade,
    Downgrade,
    Migrate,
    Replay,
    Reject,
}

/// Version components in major, minor, patch order. Migration takes
/// precedence over replay-only access at a major boundary.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out is Same) == (held == required),
    (out is Upgrade) == (held.0 == required.0 && (held.1 < required.1
        || (held.1 == required.1 && held.2 < required.2))),
    (out is Downgrade) == (held.0 == required.0 && (held.1 > required.1
        || (held.1 == required.1 && held.2 > required.2))),
    (out is Migrate) == (held.0 != required.0 && migration),
    (out is Replay) == (held.0 != required.0 && !migration && replay),
    (out is Reject) == (held.0 != required.0 && !migration && !replay),
))]
pub(super) const fn transition(
    held: (u16, u16, u16),
    required: (u16, u16, u16),
    migration: bool,
    replay: bool,
) -> Transition {
    if held.0 != required.0 {
        if migration {
            Transition::Migrate
        } else if replay {
            Transition::Replay
        } else {
            Transition::Reject
        }
    } else if held.1 == required.1 && held.2 == required.2 {
        Transition::Same
    } else if required.1 > held.1 || (required.1 == held.1 && required.2 > held.2) {
        Transition::Upgrade
    } else {
        Transition::Downgrade
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Refusal {
    Migration,
    ReplayOnly,
    Rejected,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out is None) == (step is Same || step is Upgrade || step is Downgrade),
    (step is Migrate) == (out == Some(Refusal::Migration)),
    (step is Replay) == (out == Some(Refusal::ReplayOnly)),
    (step is Reject) == (out == Some(Refusal::Rejected)),
))]
pub(super) const fn live_refusal(step: Transition) -> Option<Refusal> {
    match step {
        Transition::Same | Transition::Upgrade | Transition::Downgrade => None,
        Transition::Migrate => Some(Refusal::Migration),
        Transition::Replay => Some(Refusal::ReplayOnly),
        Transition::Reject => Some(Refusal::Rejected),
    }
}
