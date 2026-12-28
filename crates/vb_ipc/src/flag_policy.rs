#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) enum Verdict {
    Reserved,
    Invalid,
    Valid,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out == Verdict::Reserved) == ((raw & reserved) != 0),
    (out == Verdict::Valid) == ((raw & reserved) == 0 && (raw & !allowed) == 0),
))]
pub(crate) const fn classify(raw: u16, reserved: u16, allowed: u16) -> Verdict {
    if raw & reserved != 0 {
        Verdict::Reserved
    } else if raw & !allowed != 0 {
        Verdict::Invalid
    } else {
        Verdict::Valid
    }
}
