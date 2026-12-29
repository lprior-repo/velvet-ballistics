#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// The rows behind the latest retry timer of the current run attempt.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[cfg_attr(
    not(verus_keep_ghost),
    derive(Default, serde::Serialize, serde::Deserialize)
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tail {
    /// No timer counts.
    #[cfg_attr(not(verus_keep_ghost), default)]
    Absent,
    /// So many rows, at most three.
    Rows(u8),
    /// More rows than the end of a wait has. The timer was resolved long ago.
    Over,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Row {
    Timer,
    /// An operator retry retires the timers of the attempt before it.
    Checkpoint,
    Other,
}

/// The end of a wait is three rows: the start, the end of the wait and the next ticket.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (match (at, row) {
        (_, Row::Timer) => Tail::Rows(0),
        (_, Row::Checkpoint) => Tail::Absent,
        (Tail::Rows(n), Row::Other) => if n < 3 { Tail::Rows((n + 1) as u8) } else { Tail::Over },
        _ => at,
    }),
))]
pub(super) const fn after(at: Tail, row: Row) -> Tail {
    match (at, row) {
        (_, Row::Timer) => Tail::Rows(0),
        (_, Row::Checkpoint) => Tail::Absent,
        (Tail::Rows(rows), Row::Other) if rows < 3 => Tail::Rows(rows.saturating_add(1)),
        (Tail::Rows(_), Row::Other) => Tail::Over,
        (Tail::Absent | Tail::Over, Row::Other) => at,
    }
}

#[cfg(test)]
#[path = "timer_history_tests.rs"]
mod timer_history_tests;
