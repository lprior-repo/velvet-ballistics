#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// How far the rows behind a retry timer have come.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Phase {
    /// The timer is set.
    TimerSet,
    /// The failed step started again.
    Started,
    /// Its wait is over.
    Waited,
    /// The next attempt of the action is scheduled.
    Scheduled,
}

/// What one row behind the timer does, for the step and the ticket at hand.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TailRow {
    StepStarted,
    WaitResolved,
    ActionScheduled,
    Foreign,
}

/// The phase after one more row, or nothing when the row is out of place.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (match (at, row) {
        (Phase::TimerSet, TailRow::StepStarted) => Some(Phase::Started),
        (Phase::Started, TailRow::WaitResolved) => Some(Phase::Waited),
        (Phase::Waited, TailRow::ActionScheduled) => Some(Phase::Scheduled),
        _ => None,
    }),
))]
pub(super) const fn after(at: Phase, row: TailRow) -> Option<Phase> {
    match (at, row) {
        (Phase::TimerSet, TailRow::StepStarted) => Some(Phase::Started),
        (Phase::Started, TailRow::WaitResolved) => Some(Phase::Waited),
        (Phase::Waited, TailRow::ActionScheduled) => Some(Phase::Scheduled),
        _ => None,
    }
}

/// Whether the wait of the retry is over, so that the action may run again.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (at is Waited || at is Scheduled),
))]
pub(super) const fn may_run(at: Phase) -> bool {
    matches!(at, Phase::Waited | Phase::Scheduled)
}

/// Whether `seq` is the row right behind `last`.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (seq == last + 1)))]
pub(super) const fn is_next(last: u64, seq: u64) -> bool {
    match last.checked_add(1) {
        Some(next) => seq == next,
        None => false,
    }
}
