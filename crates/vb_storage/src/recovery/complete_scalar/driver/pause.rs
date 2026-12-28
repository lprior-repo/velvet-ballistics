#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Where a replay stands between two rows.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Work {
    /// The run is between two steps.
    None,
    /// A step waits for the outside, and its schedule is written.
    Suspended,
    /// The next attempt of a failed action waits for its timer.
    RetryTimer,
    /// The rows so far end in the middle of a step or of a decision.
    HalfDone,
}

/// What the replay holds besides the frame that a stored one would not.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Loose {
    /// The next row must settle a failure that no attempt follows.
    pub(super) outcome_owed: bool,
    /// A retry was chosen and its ticket has not come.
    pub(super) ticket_chosen: bool,
    /// The last row is a retry checkpoint that nothing proved.
    pub(super) checkpoint_unproven: bool,
    /// An answer was written and the question is not closed.
    pub(super) answer_held: bool,
}

/// Whether the replay can be stored here: the first step has begun, the run is not over,
/// and everything that the next row depends on has a place in the image.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (begun && !over && !(work is HalfDone) && !loose.outcome_owed && !loose.ticket_chosen
        && !loose.checkpoint_unproven && !loose.answer_held),
))]
pub(super) const fn may_store(begun: bool, over: bool, work: Work, loose: Loose) -> bool {
    let whole = !matches!(work, Work::HalfDone);
    let bound = !loose.outcome_owed && !loose.ticket_chosen;
    begun && !over && whole && bound && !loose.checkpoint_unproven && !loose.answer_held
}
