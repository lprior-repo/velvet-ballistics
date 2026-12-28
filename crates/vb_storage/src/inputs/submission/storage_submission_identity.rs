#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Equality witnesses relative to the recomputed digest and submitted inputs.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (artifact && evidence && input && run && compiled && source && workflow),
))]
pub(super) const fn coherent(
    artifact: bool,
    evidence: bool,
    input: bool,
    run: bool,
    compiled: bool,
    source: bool,
    workflow: bool,
) -> bool {
    artifact && evidence && input && run && compiled && source && workflow
}
