#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Decision {
    Missing,
    AlreadyTerminal,
    Commit,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Batch<E> {
    Foreign,
    Single(E),
    Pair(E, E),
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out == Decision::Commit) == live,
    (out == Decision::AlreadyTerminal) == (!live && retained),
    (out == Decision::Missing) == (!live && !retained),
))]
pub(super) fn decide(live: bool, retained: bool) -> Decision {
    if live {
        Decision::Commit
    } else if retained {
        Decision::AlreadyTerminal
    } else {
        Decision::Missing
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    match pending {
        None => out == Batch::Single(terminal),
        Some((owned, abandoned)) => if owned {
            out == Batch::Pair(abandoned, terminal)
        } else {
            out == Batch::<E>::Foreign
        },
    },
))]
pub(super) fn batch<E>(pending: Option<(bool, E)>, terminal: E) -> Batch<E> {
    match pending {
        None => Batch::Single(terminal),
        Some((false, _)) => Batch::Foreign,
        Some((true, abandoned)) => Batch::Pair(abandoned, terminal),
    }
}
