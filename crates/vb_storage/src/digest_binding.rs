#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// A raw content hash suffices for direct IR reads. An artifact lookup,
/// however, must always establish the artifact's own binding.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (computed && declared && evidence),
))]
pub(crate) const fn bound_artifact(computed: bool, declared: bool, evidence: bool) -> bool {
    computed && declared && evidence
}

/// Do not evaluate a fallible artifact digest for an unrelated candidate.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (complete && source && declared && evidence),
))]
pub(crate) const fn candidate(
    complete: bool,
    source: bool,
    declared: bool,
    evidence: bool,
) -> bool {
    complete && source && declared && evidence
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (scanned < limit)))]
#[cfg_attr(flux, flux_rs::sig(fn(scanned: usize, limit: usize) -> bool[scanned < limit]))]
pub(crate) const fn may_scan(scanned: usize, limit: usize) -> bool {
    scanned < limit
}
