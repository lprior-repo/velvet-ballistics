#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// What the rows of one stored run say about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) enum RowsVerdict {
    Damaged,
    Over,
    TooLarge,
    NeverAdmitted,
    Live,
}

/// Judges one run from its own rows only. Damage hides everything else, and a
/// run that is over is never too large, because none of it is loaded.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out == RowsVerdict::Damaged) == damaged,
    (out == RowsVerdict::Over) == (!damaged && over),
    (out == RowsVerdict::TooLarge) == (!damaged && !over && !fits),
    (out == RowsVerdict::NeverAdmitted) == (!damaged && !over && fits && !admitted),
    (out == RowsVerdict::Live) == (!damaged && !over && fits && admitted),
))]
pub(crate) const fn judge(damaged: bool, over: bool, fits: bool, admitted: bool) -> RowsVerdict {
    if damaged {
        RowsVerdict::Damaged
    } else if over {
        RowsVerdict::Over
    } else if !fits {
        RowsVerdict::TooLarge
    } else if admitted {
        RowsVerdict::Live
    } else {
        RowsVerdict::NeverAdmitted
    }
}
