#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (start < body && body < control && control < done),
))]
#[cfg_attr(flux, flux_rs::sig(fn(start: u16, body: u16, control: u16, done: u16) -> bool[start < body && body < control && control < done]))]
pub(super) const fn ordered(start: u16, body: u16, control: u16, done: u16) -> bool {
    start < body && body < control && control < done
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (pc == body && body < control)))]
#[cfg_attr(flux, flux_rs::sig(fn(pc: u16, body: u16, control: u16) -> bool[pc == body && body < control]))]
pub(super) const fn backedge(pc: u16, body: u16, control: u16) -> bool {
    pc == body && body < control
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (body <= node && node <= control)))]
#[cfg_attr(flux, flux_rs::sig(fn(body: u16, node: u16, control: u16) -> bool[body <= node && node <= control]))]
pub(super) const fn contains(body: u16, node: u16, control: u16) -> bool {
    body <= node && node <= control
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (done && (latched || (optional && empty)))))]
pub(super) const fn completed(done: bool, latched: bool, optional: bool, empty: bool) -> bool {
    done && (latched || (optional && empty))
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (!running || resume)))]
pub(super) const fn may_enter(running: bool, resume: bool) -> bool {
    !running || resume
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (if started { succeeded } else { pending })))]
pub(super) const fn consistent(started: bool, succeeded: bool, pending: bool) -> bool {
    (started && succeeded) || (!started && pending)
}
