#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (ticket < 131072)))]
#[cfg_attr(flux, flux_rs::sig(fn(ticket: u64) -> bool[ticket < 131072]))]
const fn valid(ticket: u64) -> bool {
    ticket < 131_072
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (ticket < 65536)))]
#[cfg_attr(flux, flux_rs::sig(fn(ticket: u64) -> bool[ticket < 65536]))]
const fn step(ticket: u64) -> bool {
    ticket < 65_536
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) enum Target {
    Step(u64),
    Slot(u64),
}

/// The high bit of the 17-bit wire ticket distinguishes slots from steps.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out is None) == (ticket >= 131072),
    match out {
        Some(Target::Step(n)) => n == ticket && n <= u16::MAX,
        Some(Target::Slot(n)) => n + 65536 == ticket && n <= u16::MAX,
        None => true,
    },
))]
pub(crate) const fn decode(ticket: u64) -> Option<Target> {
    if !valid(ticket) {
        None
    } else if step(ticket) {
        Some(Target::Step(ticket))
    } else {
        Some(Target::Slot(ticket.saturating_sub(65_536)))
    }
}
