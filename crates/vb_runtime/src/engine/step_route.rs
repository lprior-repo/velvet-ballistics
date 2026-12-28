#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (count > 0)))]
#[cfg_attr(flux, flux_rs::sig(fn(count: usize) -> bool[count > 0]))]
pub(crate) const fn contracted(count: usize) -> bool {
    count != 0
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (!action_signal || wait_or_ask)))]
pub(crate) const fn route_error(action_signal: bool, wait_or_ask: bool) -> bool {
    !action_signal || wait_or_ask
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (continued || finished)))]
pub(crate) const fn success(continued: bool, finished: bool) -> bool {
    continued || finished
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (safe && transient)))]
pub(crate) const fn retry(safe: bool, transient: bool) -> bool {
    safe && transient
}
