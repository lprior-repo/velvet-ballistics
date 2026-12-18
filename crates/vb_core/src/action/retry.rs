#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (ticket > 0 && ticket <= limit),
))]
#[cfg_attr(flux, flux_rs::sig(fn(ticket: u16, limit: u16) -> bool[0 < ticket && ticket <= limit]))]
pub fn valid_ticket(ticket: u16, limit: u16) -> bool {
    ticket > 0 && ticket <= limit
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (attempt > 0 && attempt < limit),
))]
#[cfg_attr(flux, flux_rs::sig(fn(attempt: u16, limit: u16) -> bool[0 < attempt && attempt < limit]))]
pub fn can_advance(attempt: u16, limit: u16) -> bool {
    attempt > 0 && attempt < limit
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if ticket == 0 || ticket >= limit || recorded >= limit {
        None
    } else if recorded > ticket {
        Some((recorded + 1) as u16)
    } else {
        Some((ticket + 1) as u16)
    }),
))]
pub fn next_attempt(recorded: u16, ticket: u16, limit: u16) -> Option<u16> {
    if !can_advance(ticket, limit) || recorded >= limit {
        return None;
    }
    recorded.max(ticket).checked_add(1)
}

#[cfg(kani)]
#[kani::proof]
fn retry_boundaries() {
    let recorded: u16 = kani::any();
    let ticket: u16 = kani::any();
    let limit: u16 = kani::any();
    let current = if ticket > recorded { ticket } else { recorded };
    let next = next_attempt(recorded, ticket, limit);
    kani::assert(
        valid_ticket(ticket, limit) == (1..=limit).contains(&ticket),
        "ticket validation matches one-based bound",
    );
    kani::assert(
        next.is_some() == (ticket != 0 && current < limit),
        "retry iff nonzero ticket and remaining capacity",
    );
    if let Some(n) = next {
        kani::assert(
            n > current && n <= limit && n - current == 1,
            "retry increments once without wrapping",
        );
    }
    kani::cover!(
        next == Some(u16::MAX) && recorded > ticket,
        "retry reaches final recorded attempt"
    );
    kani::cover!(
        ticket == limit && ticket > 0 && next.is_none(),
        "exhaustion refuses retry"
    );
}
