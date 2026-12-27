#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Fence for the next ticket after the highest fence already journaled.
/// `None` when the counter is exhausted.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if highest == 0xFFFF_FFFF_FFFF_FFFFu64 { None::<u64> } else { Some((highest + 1) as u64) }),
))]
pub(crate) const fn next_fence(highest: u64) -> Option<u64> {
    highest.checked_add(1)
}

/// Counter after a journaled fence is restored: never below either input.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if journaled > counter { journaled } else { counter }),
))]
#[cfg_attr(flux, flux_rs::sig(fn(counter: u64, journaled: u64) -> u64{v: v >= counter && v >= journaled && (v == counter || v == journaled)}))]
pub(crate) const fn restored_counter(counter: u64, journaled: u64) -> u64 {
    if journaled > counter {
        journaled
    } else {
        counter
    }
}

/// Whether a completion with `token` may act: only the latest fence of a run
/// may. Zero stands for a caller without fences, and a run without a fence
/// after a restart has nothing to compare with.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (token == 0 || latest is None || latest == Some(token)),
))]
pub(crate) const fn may_act(latest: Option<u64>, token: u64) -> bool {
    match latest {
        Some(latest) => token == 0 || token == latest,
        None => true,
    }
}
