#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

// Refuse before looking up any pending boundary in the workflow.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(missing => ensures
    !missing == (!budgeted || seen),
))]
pub(super) const fn missing_origin(budgeted: bool, seen: bool) -> bool {
    budgeted && !seen
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Ending {
    Incomplete,
    Parallel,
    NoTerminal,
    Valid,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out == Ending::Incomplete) == (active && !pending),
    (out == Ending::Parallel) == ((!active || pending) && scalar && count > 0),
    (out == Ending::NoTerminal) == ((!active || pending) && (!scalar || count == 0)
        && finished && !terminal),
    (out == Ending::Valid) == ((!active || pending) && (!scalar || count == 0)
        && (!finished || terminal)),
))]
pub(super) const fn decide(
    active: bool,
    pending: bool,
    scalar: bool,
    count: u16,
    finished: bool,
    terminal: bool,
) -> Ending {
    if active && !pending {
        Ending::Incomplete
    } else if scalar && count != 0 {
        Ending::Parallel
    } else if finished && !terminal {
        Ending::NoTerminal
    } else {
        Ending::Valid
    }
}
