#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (relaxed || journaled || strict)))]
pub(super) const fn supported(relaxed: bool, journaled: bool, strict: bool) -> bool {
    strict || journaled || relaxed
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (canonical && named)))]
pub(super) const fn checksum(canonical: bool, named: bool) -> bool {
    canonical && named
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (source && policy && ir && proof && capabilities)))]
pub(super) const fn bindings(
    source: bool,
    policy: bool,
    ir: bool,
    proof: bool,
    capabilities: bool,
) -> bool {
    source && policy && ir && proof && capabilities
}
