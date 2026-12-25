#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Whether a run's rows count against the live startup budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) enum Charge {
    /// Admitted and unfinished: its rows count against the live budget.
    Live,
    /// Never admitted, or finished: visited, but its rows do not count.
    Free,
}

/// Charged exactly when the run was admitted and its newest event is not terminal.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (admitted && !terminal),
))]
pub(crate) const fn charges_live(admitted: bool, terminal: bool) -> bool {
    admitted && !terminal
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out == Charge::Live) == (admitted && !terminal),
))]
pub(crate) const fn charge_for(admitted: bool, terminal: bool) -> Charge {
    if charges_live(admitted, terminal) {
        Charge::Live
    } else {
        Charge::Free
    }
}
