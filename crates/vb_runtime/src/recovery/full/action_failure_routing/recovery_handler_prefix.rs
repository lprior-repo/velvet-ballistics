#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// The node is a Do only when its action is present.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == ((running || failed) && expected == Some(action)),
))]
pub(super) fn restorable(running: bool, failed: bool, expected: Option<u16>, action: u16) -> bool {
    (running || failed) && matches!(expected, Some(id) if id == action)
}

/// The schedule must agree with the Do's two slots and the failed invocation.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (slots.0 == Some(input) && slots.1 == Some(output)
        && ticket.0 == failure.0 && ticket.1 == failure.1),
))]
pub(super) fn ticket_fits(
    slots: (Option<u16>, Option<u16>),
    input: u16,
    output: u16,
    ticket: (u16, u16),
    failure: (u16, u16),
) -> bool {
    matches!(slots, (Some(i), Some(o)) if i == input && o == output)
        && ticket.0 == failure.0
        && ticket.1 == failure.1
}

#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum BeforeAsk {
    Started(u16),
    Succeeded(u16),
    Deadline(u16, u64),
    Other(bool),
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (step == handler || body == Some(step)),
))]
pub(super) fn on_route(handler: u16, body: Option<u16>, step: u16) -> bool {
    step == handler || matches!(body, Some(work) if work == step)
}

/// Recognize a candidate Ask prefix, not a valid transition sequence. An
/// unreachable candidate is a divergence, not permission to resume the Ask.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == match row {
        BeforeAsk::Started(s) => s == handler || body == Some(s),
        BeforeAsk::Succeeded(s) => body.is_some() && s == handler,
        BeforeAsk::Deadline(s, at) => s == ask && at == seq,
        BeforeAsk::Other(keeps_position) => keeps_position,
    },
))]
pub(super) fn precedes_ask(
    handler: u16,
    body: Option<u16>,
    ask: u16,
    seq: u64,
    row: BeforeAsk,
) -> bool {
    match row {
        BeforeAsk::Started(s) => on_route(handler, body, s),
        BeforeAsk::Succeeded(s) => s == handler && body.is_some(),
        BeforeAsk::Deadline(s, at) => at == seq && s == ask,
        BeforeAsk::Other(keeps) => keeps,
    }
}
