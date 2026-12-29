#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// An action may be issued again under a new ticket only when its last
/// invocation is settled and a loop edge or a validated operator reset
/// separates the calls. Neither path may skip dispatch or settlement.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (settled && continues && dispatches && crossed),
))]
pub(super) const fn may_issue_again(
    settled: bool,
    continues: bool,
    dispatches: bool,
    crossed: bool,
) -> bool {
    settled && continues && dispatches && crossed
}

/// The last invocation is over: it failed and no retry is owed, or it completed
/// under the ticket that was scheduled.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if failed { !completed && !retry_owed } else { completed_this_ticket }),
))]
pub(super) const fn settled(
    failed: bool,
    completed: bool,
    retry_owed: bool,
    completed_this_ticket: bool,
) -> bool {
    if failed {
        !completed && !retry_owed
    } else {
        completed_this_ticket
    }
}

#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) struct Start {
    pub(super) run: u64,
    pub(super) step: u16,
    pub(super) run_attempt: u16,
    pub(super) row: u64,
}

#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) struct Schedule {
    pub(super) run: u64,
    pub(super) step: u16,
    pub(super) run_attempt: u16,
    pub(super) attempt: u16,
    pub(super) capacity: u16,
    pub(super) sequence: u64,
}

/// The attempt of the next ticket of a step that no retry was selected for, behind a ticket that
/// stood at `last`. A new call starts at the first attempt. In the journals of older releases
/// it can keep the attempt reached, including at an old operator redrive.
/// The new same-sequence operator path is checked separately by `scalar_reset`.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (offered == (if last == 0 { 1 } else { last }) || (new_call && offered == 1)),
))]
pub(super) const fn attempt_follows(last: u16, offered: u16, new_call: bool) -> bool {
    let reached = if last == 0 { 1 } else { last };
    offered == reached || (new_call && offered == 1)
}

/// The offered ticket follows the row that started its step, belongs to the
/// same run and run attempt as the old one, starts at the first
/// attempt or keeps the one that the step had reached, and carries a later sequence number.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (same_payload
        && start.row + 1 == row
        && offered.run == start.run && offered.run == old.run
        && offered.step == start.step
        && offered.run_attempt == start.run_attempt && offered.run_attempt == old.run_attempt
        && (offered.attempt == 1 || (offered.attempt == old.attempt && old.attempt != 0))
        && offered.capacity == old.capacity
        && offered.sequence > old.sequence),
))]
pub(super) fn continues(
    start: Start,
    row: u64,
    offered: Schedule,
    old: Schedule,
    same_payload: bool,
) -> bool {
    let same_run = offered.run == start.run
        && offered.run == old.run
        && offered.run_attempt == start.run_attempt
        && offered.run_attempt == old.run_attempt;
    same_payload
        && same_run
        && start.row.checked_add(1) == Some(row)
        && offered.step == start.step
        && attempt_follows(old.attempt, offered.attempt, true)
        && offered.capacity == old.capacity
        && offered.sequence > old.sequence
}

/// The independent operator path: a failed invocation, not a loop turn.
/// The start must name the immediate successor run attempt and the ticket
/// must be the first attempt under unchanged admission and action evidence.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (failed && same_payload && start.row + 1 == row
        && offered.run == start.run && offered.run == old.run
        && offered.step == start.step && offered.step == old.step
        && offered.run_attempt == start.run_attempt && old.run_attempt > 0
        && offered.run_attempt == old.run_attempt + 1 && offered.attempt == 1
        && offered.capacity == old.capacity && offered.sequence > old.sequence),
))]
pub(super) fn operator_reset(
    start: Start,
    row: u64,
    offered: Schedule,
    old: Schedule,
    same_payload: bool,
    failed: bool,
) -> bool {
    failed
        && same_payload
        && start.row.checked_add(1) == Some(row)
        && offered.run == start.run
        && offered.run == old.run
        && offered.step == start.step
        && offered.step == old.step
        && offered.run_attempt == start.run_attempt
        && old.run_attempt > 0
        && old.run_attempt.checked_add(1) == Some(offered.run_attempt)
        && offered.sequence > old.sequence
        && offered.attempt == 1
        && offered.capacity == old.capacity
}

/// Scalar recovery has already granted the checkpoint and authenticated the
/// current run attempt. The reopened step may retain its sequence at exhaustion.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (epoch > 1 && offered.run_attempt == epoch && offered.attempt == 1
        && offered.sequence == call && last == offered.capacity && last > 0),
))]
pub(super) const fn scalar_reset(epoch: u16, offered: Schedule, last: u16, call: u64) -> bool {
    epoch > 1
        && offered.run_attempt == epoch
        && offered.attempt == 1
        && offered.sequence == call
        && last == offered.capacity
        && last > 0
}

/// The plan sends exactly this action, with these slots, from this step.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (valid_key && same_action && same_input && same_output),
))]
pub(super) const fn dispatches(
    valid_key: bool,
    same_action: bool,
    same_input: bool,
    same_output: bool,
) -> bool {
    valid_key && same_action && same_input && same_output
}

/// One journal row, as the search back through a run's history sees it.
#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Row {
    /// The step's last invocation ended here, under the scheduled ticket or not.
    Ended {
        same_ticket: bool,
    },
    Started {
        step: u16,
        run_attempt: u16,
    },
    LoopControl {
        body: u16,
        control: u16,
    },
    Other,
}

#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) struct Search {
    pub(super) crossed: bool,
    pub(super) next_start: Option<(u16, u16)>,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Look {
    Further(Search),
    Decided(bool),
}

/// Reads one row, newest first. `next_start` is the start that follows the row.
/// A loop around the step went back to its body when its control row is
/// followed by a start of that body in the same run attempt.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == match row {
        Row::Ended { same_ticket } => Look::Decided(search.crossed && same_ticket),
        Row::Started { step: started, run_attempt: at } => Look::Further(Search {
            crossed: search.crossed, next_start: Some((started, at)) }),
        Row::LoopControl { body, control } => Look::Further(Search {
            crossed: search.crossed || (search.next_start == Some((body, run_attempt))
                && body <= step && step < control),
            next_start: search.next_start }),
        Row::Other => Look::Further(search),
    },
))]
pub(super) fn look_back(search: Search, row: Row, step: u16, run_attempt: u16) -> Look {
    match row {
        Row::Ended { same_ticket } => Look::Decided(search.crossed && same_ticket),
        Row::Started { step, run_attempt } => Look::Further(Search {
            crossed: search.crossed,
            next_start: Some((step, run_attempt)),
        }),
        Row::LoopControl { body, control } => {
            let restarted = match search.next_start {
                Some((started, attempt)) => started == body && attempt == run_attempt,
                None => false,
            };
            Look::Further(Search {
                crossed: search.crossed || (restarted && body <= step && step < control),
                next_start: search.next_start,
            })
        }
        Row::Other => Look::Further(search),
    }
}
