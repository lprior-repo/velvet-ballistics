#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (identified && approver && signed && approval)))]
pub(super) const fn issuable(
    identified: bool,
    approver: bool,
    signed: bool,
    approval: bool,
) -> bool {
    approval && identified && approver && signed
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == ((required && present && valid) || (!required && !present))))]
pub(super) const fn field(required: bool, present: bool, valid: bool) -> bool {
    required == present && (!present || valid)
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (trust != escalated && receipt == approval && !(escalated && receipt))))]
pub(super) const fn bound(escalated: bool, approval: bool, trust: bool, receipt: bool) -> bool {
    trust != escalated && receipt == approval && (!escalated || !receipt)
}
