#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Live recovery may not invent a missing budget origin.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == if budgeted && recovered.is_none() { Err(()) } else { Ok(recovered) },
))]
pub(super) fn resolve(recovered: Option<u64>, budgeted: bool) -> Result<Option<u64>, ()> {
    match (recovered, budgeted) {
        (None, true) => Err(()),
        _ => Ok(recovered),
    }
}

/// Terminal validation checks a recorded deadline only when both inputs exist.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out.is_some() == (origin.is_some() && budget.is_some()),
    out matches Some((time, limit)) ==> origin == Some(time) && budget == Some(limit),
))]
pub(super) fn terminal<T>(origin: Option<u64>, budget: Option<T>) -> Option<(u64, T)> {
    match (origin, budget) {
        (Some(started), Some(limit)) => Some((started, limit)),
        _ => None,
    }
}
