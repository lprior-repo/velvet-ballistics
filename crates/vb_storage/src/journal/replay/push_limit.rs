#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
pub(super) const fn push(held: usize, limit: usize) -> ReplayPushLimitDecision {
    let observed = held.saturating_add(1);
    if held < limit {
        ReplayPushLimitDecision::Accept { observed }
    } else {
        ReplayPushLimitDecision::TooMany { limit, observed }
    }
}
