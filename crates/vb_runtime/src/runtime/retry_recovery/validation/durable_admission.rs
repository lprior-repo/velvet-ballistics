#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Tenant comes from a separate journal row, not the recorded admission.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) struct Agreement {
    pub(crate) artifact: bool,
    pub(crate) policy: bool,
    pub(crate) pin: bool,
    pub(crate) budget: bool,
    pub(crate) grants: bool,
    pub(crate) tenant: bool,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out <==> (a.artifact && a.policy && a.pin && a.budget && a.grants && a.tenant),
))]
pub(crate) fn agrees(a: Agreement) -> bool {
    a.artifact && a.policy && a.pin && a.budget && a.grants && a.tenant
}
