#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy)]
pub(super) enum Suspension {
    Until,
    Event(bool),
    Ask(bool),
    Other,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if ask { kind == Suspension::Ask(true) } else {
        kind == Suspension::Until || kind == Suspension::Event(true)
    }),
))]
pub(super) fn timed(kind: Suspension, ask: bool) -> bool {
    match kind {
        Suspension::Until => !ask,
        Suspension::Event(has_deadline) => !ask && has_deadline,
        Suspension::Ask(has_deadline) => ask && has_deadline,
        Suspension::Other => false,
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (attempt == 1 && step == succeeded && answer == slot && answer == output
        && rows.0 as int + 1 == rows.1 as int && rows.1 as int + 1 == rows.2 as int),
))]
pub(super) fn answer_matches(
    attempt: u16,
    step: u16,
    succeeded: u16,
    answer: u16,
    slot: u16,
    output: u16,
    rows: (u64, u64, u64),
) -> bool {
    attempt == 1
        && step == succeeded
        && answer == slot
        && answer == output
        && rows.0.checked_add(1) == Some(rows.1)
        && rows.1.checked_add(1) == Some(rows.2)
}
