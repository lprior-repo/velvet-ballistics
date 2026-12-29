#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Absence is a distinct completion error, not a disagreement.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (match evidence { None => None, Some(fields) => Some(fields.0 && fields.1 && fields.2) }),
))]
pub(super) const fn completion(evidence: Option<(bool, bool, bool)>) -> Option<bool> {
    match evidence {
        Some((ticket, output, abi)) => Some(ticket && output && abi),
        None => None,
    }
}

/// Failure rows without a scheduled ticket carry their own attempt.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (scheduled is None || scheduled == Some(attempt)),
))]
pub(super) const fn failure(scheduled: Option<u16>, attempt: u16) -> bool {
    match scheduled {
        Some(expected) => expected == attempt,
        None => true,
    }
}
