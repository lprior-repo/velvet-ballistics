#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (body <= failed < control),
))]
#[cfg_attr(flux, flux_rs::sig(fn(body: u16, failed: u16, control: u16) -> bool[body <= failed && failed < control]))]
pub(super) fn owns_failure(body: u16, failed: u16, control: u16) -> bool {
    body <= failed && failed < control
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (current < handler <= control),
))]
#[cfg_attr(flux, flux_rs::sig(fn(current: u16, handler: u16, control: u16) -> bool[current < handler && handler <= control]))]
pub(super) fn advances(current: u16, handler: u16, control: u16) -> bool {
    current < handler && handler <= control
}

#[cfg(kani)]
#[kani::proof]
fn handler_progress() {
    let body: u16 = kani::any();
    let failed: u16 = kani::any();
    let control: u16 = kani::any();
    let handler: u16 = kani::any();
    let owned = owns_failure(body, failed, control);
    let forward = advances(failed, handler, control);
    kani::assert(
        owned == (body..control).contains(&failed),
        "failed step belongs to the open-ended body",
    );
    kani::assert(
        forward == (handler != failed && (failed..=control).contains(&handler)),
        "handler must advance without leaving the owner",
    );
    if owned && forward {
        kani::assert(
            control - handler < control - failed,
            "handler strictly decreases remaining distance",
        );
        kani::assert(
            handler == control || owns_failure(body, handler, control),
            "failed intermediate handler stays owned",
        );
    }
    kani::cover!(
        owned && forward && handler == control && control == u16::MAX,
        "maximum control is reachable"
    );
    kani::cover!(
        owned && !forward && handler > control,
        "foreign handler refused"
    );
}
