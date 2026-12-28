#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// A floor after one more generation went. It never falls.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if floor >= generation { floor } else { generation }),
))]
pub(crate) const fn raise(floor: u64, generation: u64) -> u64 {
    if floor >= generation {
        floor
    } else {
        generation
    }
}

/// The floor of one run: every generation up to it is gone. A run whose
/// generations were chosen by hand has a floor of its own beside the shared one.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (match own { Some(own) => if own >= shared { own } else { shared }, None => shared }),
))]
pub(crate) const fn of_run(own: Option<u64>, shared: u64) -> u64 {
    match own {
        Some(own) => raise(own, shared),
        None => shared,
    }
}

/// Both floors after a timer of the run went. A run with a floor of its own
/// does not raise the shared one.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (match own {
        Some(own) => (Some(if own >= generation { own } else { generation }), shared),
        None => (None, if shared >= generation { shared } else { generation }),
    }),
))]
pub(crate) const fn retire(own: Option<u64>, shared: u64, generation: u64) -> (Option<u64>, u64) {
    match own {
        Some(own) => (Some(raise(own, generation)), shared),
        None => (None, raise(shared, generation)),
    }
}

/// A floor of its own says something only while it lies above the shared one.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (own > shared)))]
pub(crate) const fn still_counts(own: u64, shared: u64) -> bool {
    own > shared
}
