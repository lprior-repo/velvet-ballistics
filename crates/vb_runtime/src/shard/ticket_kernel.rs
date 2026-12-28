#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// The fields of an action ticket that say which invocation it belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) struct Invocation {
    pub(crate) run: u64,
    pub(crate) step: u16,
    pub(crate) action: u16,
    pub(crate) sequence: u64,
    pub(crate) run_attempt: u16,
    pub(crate) attempt: u16,
    pub(crate) capacity: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) enum AttemptVerdict {
    Current,
    StaleRun,
    OutOfBounds,
    StaleAttempt,
    /// No such attempt was started yet.
    Unknown,
}

/// Whether a result speaks for the attempt that is running now. The run's
/// attempt is judged first, then the bounds, then the action's attempt.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if run_attempt != current_run { AttemptVerdict::StaleRun }
        else if attempt == 0 || capacity == 0 || attempt > capacity { AttemptVerdict::OutOfBounds }
        else if attempt < current { AttemptVerdict::StaleAttempt }
        else if attempt > current { AttemptVerdict::Unknown }
        else { AttemptVerdict::Current }),
))]
pub(crate) const fn judge_attempt(
    run_attempt: u16,
    current_run: u16,
    attempt: u16,
    capacity: u16,
    current: u16,
) -> AttemptVerdict {
    if run_attempt != current_run {
        AttemptVerdict::StaleRun
    } else if !in_bounds(attempt, capacity) {
        AttemptVerdict::OutOfBounds
    } else if attempt < current {
        AttemptVerdict::StaleAttempt
    } else if attempt > current {
        AttemptVerdict::Unknown
    } else {
        AttemptVerdict::Current
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (0 < attempt <= capacity),
))]
#[cfg_attr(flux, flux_rs::sig(fn(attempt: u16, capacity: u16) -> bool[0 < attempt && attempt <= capacity]))]
pub(crate) const fn in_bounds(attempt: u16, capacity: u16) -> bool {
    attempt != 0 && capacity != 0 && attempt <= capacity
}

/// The attempt that a scheduled ticket runs as: the highest known, at least the
/// first. The flag says whether the ticket has room for it.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out.0 >= 1, out.0 >= recorded, out.0 >= offered,
    out.0 == 1 || out.0 == recorded || out.0 == offered,
    out.1 == (out.0 <= capacity),
))]
pub(crate) const fn scheduled_attempt(recorded: u16, offered: u16, capacity: u16) -> (u16, bool) {
    let known = if recorded > offered {
        recorded
    } else {
        offered
    };
    let attempt = if known == 0 { 1 } else { known };
    (attempt, attempt <= capacity)
}

/// The attempt a step is known to have reached once a ticket was scheduled.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if offered > recorded { offered } else { recorded }),
))]
#[cfg_attr(flux, flux_rs::sig(fn(recorded: u16, offered: u16) -> u16{v: v >= recorded && v >= offered && (v == recorded || v == offered)}))]
pub(crate) const fn recorded_attempt(recorded: u16, offered: u16) -> u16 {
    if offered > recorded {
        offered
    } else {
        recorded
    }
}

/// A result of the same invocation from an earlier attempt of the run.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (0 < ticket.run_attempt < pending.run_attempt
        && Invocation { run_attempt: pending.run_attempt, ..ticket } == pending
        && 0 < ticket.attempt <= ticket.capacity),
))]
pub(crate) const fn from_earlier_run_attempt(ticket: Invocation, pending: Invocation) -> bool {
    ticket.run_attempt > 0
        && ticket.run_attempt < pending.run_attempt
        && in_bounds(ticket.attempt, ticket.capacity)
        && same_place(ticket, pending)
        && ticket.sequence == pending.sequence
        && ticket.attempt == pending.attempt
}

/// A result of an earlier attempt of the same action at the same step.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (0 < ticket.attempt < pending.attempt && ticket.sequence <= pending.sequence
        && ticket.run == pending.run && ticket.step == pending.step
        && ticket.action == pending.action && ticket.capacity == pending.capacity),
))]
pub(crate) const fn from_earlier_action_attempt(ticket: Invocation, pending: Invocation) -> bool {
    ticket.attempt > 0
        && ticket.attempt < pending.attempt
        && same_place(ticket, pending)
        && ticket.sequence <= pending.sequence
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (ticket.run == pending.run && ticket.step == pending.step
        && ticket.action == pending.action && ticket.capacity == pending.capacity),
))]
const fn same_place(ticket: Invocation, pending: Invocation) -> bool {
    ticket.run == pending.run
        && ticket.step == pending.step
        && ticket.action == pending.action
        && ticket.capacity == pending.capacity
}

/// Whether a result may close the step it names: the step runs, and it is the
/// action of the ticket that it runs.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (step_runs && action == Some(ticket_action)),
))]
pub(crate) const fn closes_step(step_runs: bool, action: Option<u16>, ticket_action: u16) -> bool {
    match action {
        Some(action) => step_runs && action == ticket_action,
        None => false,
    }
}
