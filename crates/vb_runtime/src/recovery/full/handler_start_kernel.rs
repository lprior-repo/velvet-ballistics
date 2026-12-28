#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// The last two rows that moved the run, as far as they are a failed action and the start
/// of a step.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[cfg_attr(
    not(verus_keep_ghost),
    derive(Default, serde::Serialize, serde::Deserialize)
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LastMoves {
    #[cfg_attr(not(verus_keep_ghost), default)]
    Other,
    /// The action of this step failed.
    Failed(u16),
    /// Right behind the failure of the first step, the second one started.
    StartedBehind(u16, u16),
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Move {
    ActionFailed(u16),
    Started(u16),
    /// The row leaves the run where it stood.
    None,
    Other,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (match (before, row) {
        (_, Move::None) => before,
        (_, Move::ActionFailed(step)) => LastMoves::Failed(step),
        (LastMoves::Failed(failed), Move::Started(step)) => LastMoves::StartedBehind(failed, step),
        _ => LastMoves::Other,
    }),
))]
pub(super) const fn after(before: LastMoves, row: Move) -> LastMoves {
    match (before, row) {
        (_, Move::None) => before,
        (_, Move::ActionFailed(step)) => LastMoves::Failed(step),
        (LastMoves::Failed(failed), Move::Started(step)) => LastMoves::StartedBehind(failed, step),
        (_, Move::Started(_) | Move::Other) => LastMoves::Other,
    }
}
