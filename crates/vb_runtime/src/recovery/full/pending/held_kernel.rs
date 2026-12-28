#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// What the rows so far say about the ticket of one action of one step.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Held {
    /// No ticket is out.
    Nothing,
    Ticket,
    /// A row was wrong. No later row makes that good.
    Refused,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Row {
    /// The action was scheduled with a valid ticket. `same`: with the one that is out.
    Scheduled {
        same: bool,
    },
    Invalid,
    Resolved,
}

/// A second, different ticket while one is out means that one of them was forged.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (match (held, row) {
        (Held::Refused, _) => Held::Refused,
        (_, Row::Invalid) => Held::Refused,
        (Held::Ticket, Row::Scheduled { same: false }) => Held::Refused,
        (_, Row::Scheduled { .. }) => Held::Ticket,
        (_, Row::Resolved) => Held::Nothing,
    }),
))]
pub(super) const fn after(held: Held, row: Row) -> Held {
    match (held, row) {
        (Held::Refused, _) | (_, Row::Invalid) | (Held::Ticket, Row::Scheduled { same: false }) => {
            Held::Refused
        }
        (_, Row::Scheduled { .. }) => Held::Ticket,
        (_, Row::Resolved) => Held::Nothing,
    }
}
