#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (workflow && slots && inputs && resources),
))]
pub(crate) const fn projection(workflow: bool, slots: bool, inputs: bool, resources: bool) -> bool {
    workflow && slots && inputs && resources
}

#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) enum Bundle {
    Matched,
    ProjectionMismatch,
    NonCanonical,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out is Matched) == (workflow && roots && checkpoint),
    (out is NonCanonical) == (workflow && !roots),
    (out is ProjectionMismatch) == (!workflow || (roots && !checkpoint)),
))]
pub(crate) const fn bundle_status(workflow: bool, roots: bool, checkpoint: bool) -> Bundle {
    if !workflow {
        Bundle::ProjectionMismatch
    } else if !roots {
        Bundle::NonCanonical
    } else if !checkpoint {
        Bundle::ProjectionMismatch
    } else {
        Bundle::Matched
    }
}

/// A scalar row binds its digest to a workflow or owner. An owned row
/// binds its digest to the current wire version.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (identity && digest)))]
pub(crate) const fn intact(identity: bool, digest: bool) -> bool {
    identity && digest
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (sequence == owner)))]
pub(crate) const fn owner_matches(sequence: u64, owner: u64) -> bool {
    sequence == owner
}
