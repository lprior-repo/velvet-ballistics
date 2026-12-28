#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(test, derive(Debug, Clone, Copy, PartialEq, Eq))]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) enum ReplayPushLimitDecision {
    Accept { observed: usize },
    TooMany { limit: usize, observed: usize },
}

/// Whether a replay that holds `held` rows may hold one more.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if held < limit { ReplayPushLimitDecision::Accept { observed: (held + 1) as usize } }
        else { ReplayPushLimitDecision::TooMany {
            limit, observed: if held < usize::MAX { (held + 1) as usize } else { usize::MAX } } }),
))]
pub(crate) const fn push(held: usize, limit: usize) -> ReplayPushLimitDecision {
    let observed = held.saturating_add(1);
    if has_place(held, limit) {
        ReplayPushLimitDecision::Accept { observed }
    } else {
        ReplayPushLimitDecision::TooMany { limit, observed }
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (held < limit)))]
#[cfg_attr(flux, flux_rs::sig(fn(held: usize, limit: usize) -> bool[held < limit]))]
const fn has_place(held: usize, limit: usize) -> bool {
    held < limit
}
