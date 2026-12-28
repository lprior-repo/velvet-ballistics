#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// The tables of a shard that have a run.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Places {
    /// Its state is held at rest.
    pub(crate) held: bool,
    /// Its state is out for a step.
    pub(crate) out: bool,
    /// It has a place in the life cycle.
    pub(crate) tracked: bool,
    /// It has ended here.
    pub(crate) ended: bool,
}

/// Whether the shard still owns the run, so that nobody may start it again or
/// give back what it holds.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (places.held || places.out || places.tracked),
))]
pub(crate) const fn is_live(places: Places) -> bool {
    places.held || places.out || places.tracked
}

/// Whether the shard may take the number for a new run.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == !(places.held || places.out || places.tracked || places.ended),
))]
pub(crate) const fn is_free(places: Places) -> bool {
    !is_live(places) && !places.ended
}

/// Whether requests for the run go to this shard.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (held || ended)))]
pub(crate) const fn belongs_here(held: bool, ended: bool) -> bool {
    held || ended
}
