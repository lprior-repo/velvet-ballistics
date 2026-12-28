#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// What tells one dispatch of an action from another in the history of a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(not(verus_keep_ghost), derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) struct Call {
    pub(crate) run_attempt: u16,
    pub(crate) step: u16,
    pub(crate) seq: u64,
    pub(crate) attempt: u16,
}

/// The tickets a run attempt has issued. A step in a loop issues one per pass; a retry
/// uses the ticket of its call again and costs one more unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(not(verus_keep_ghost), derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) struct Issued {
    pub(crate) last: Call,
    pub(crate) tickets: u64,
    pub(crate) cost: u64,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    before.tickets == 0 || call.run_attempt > before.last.run_attempt
        ==> out == (Issued { last: call, tickets: 1, cost: 1 }),
    before.tickets > 0 && call.run_attempt <= before.last.run_attempt
        && call.step == before.last.step && call.seq == before.last.seq
        ==> out.tickets == before.tickets
            && (call.attempt <= before.last.attempt ==> out == before)
            && (call.attempt > before.last.attempt && before.cost < u64::MAX
                ==> out.last == call && out.cost == before.cost + 1),
    before.tickets > 0 && call.run_attempt <= before.last.run_attempt
        && (call.step != before.last.step || call.seq != before.last.seq)
        && before.tickets < u64::MAX && before.cost < u64::MAX
        ==> out == (Issued {
            last: call,
            tickets: (before.tickets + 1) as u64,
            cost: (before.cost + 1) as u64,
        }),
    out.tickets >= before.tickets || call.run_attempt > before.last.run_attempt,
))]
pub(crate) const fn after(before: Issued, call: Call) -> Issued {
    if before.tickets == 0 || call.run_attempt > before.last.run_attempt {
        return Issued {
            last: call,
            tickets: 1,
            cost: 1,
        };
    }
    if call.step != before.last.step || call.seq != before.last.seq {
        return Issued {
            last: call,
            tickets: before.tickets.saturating_add(1),
            cost: before.cost.saturating_add(1),
        };
    }
    if call.attempt > before.last.attempt {
        return Issued {
            last: call,
            tickets: before.tickets,
            cost: before.cost.saturating_add(1),
        };
    }
    before
}

/// Whether a ticket belongs to the call that was issued last: a retry of it, or the call that
/// an operator starts again in the next run attempt. Any other ticket begins a call. A run
/// without a counted ticket goes on from what its state knows.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (before.tickets == 0
        || (call.step == before.last.step && call.seq == before.last.seq)),
))]
pub(crate) const fn goes_on(before: Issued, call: Call) -> bool {
    before.tickets == 0 || (call.step == before.last.step && call.seq == before.last.seq)
}
