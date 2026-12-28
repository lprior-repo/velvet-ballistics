#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Invalid {
    Gate,
    Approver,
    Requester,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out.is_none() == (gate && approver && requester),
    (out == Some(Invalid::Gate)) == !gate,
    (out == Some(Invalid::Approver)) == (gate && !approver),
    (out == Some(Invalid::Requester)) == (gate && approver && !requester),
))]
pub(super) const fn check(gate: bool, approver: bool, requester: bool) -> Option<Invalid> {
    if !gate {
        Some(Invalid::Gate)
    } else if !approver {
        Some(Invalid::Approver)
    } else if !requester {
        Some(Invalid::Requester)
    } else {
        None
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (same_requester && role)))]
pub(super) const fn submitted(same_requester: bool, role: bool) -> bool {
    same_requester && role
}
