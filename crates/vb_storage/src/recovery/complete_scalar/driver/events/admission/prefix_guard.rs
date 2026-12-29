#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy)]
pub(super) struct Prefix {
    pub(super) accepted: bool,
    pub(super) admitted: bool,
    pub(super) closed: bool,
    pub(super) origin: bool,
    pub(super) next: u64,
    pub(super) compatibility: bool,
    pub(super) tenant: bool,
    pub(super) budgeted: bool,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (p.accepted && p.admitted && !p.closed && !p.origin && p.next == seq),
))]
fn open(p: Prefix, seq: u64) -> bool {
    p.accepted && p.admitted && !p.closed && !p.origin && seq == p.next
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (p.accepted && p.admitted && !p.closed && !p.origin && p.next == seq
        && !(if compatibility { p.compatibility } else { p.tenant })),
))]
pub(super) fn optional(p: Prefix, seq: u64, compatibility: bool) -> bool {
    open(p, seq)
        && if compatibility {
            !p.compatibility
        } else {
            !p.tenant
        }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (p.accepted && p.admitted && p.budgeted && !p.closed && !p.origin && p.next == seq),
))]
pub(super) fn origin(p: Prefix, seq: u64) -> bool {
    open(p, seq) && p.budgeted
}
