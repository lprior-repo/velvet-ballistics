#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Whether a row continues its history: it is the first one, the row before it is
/// there, or it stands where a snapshot ends.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (seq == 0 || previous_held
        || (snapshot matches Some(last) && (seq == last || seq == last + 1))),
))]
pub(super) const fn continues(seq: u64, previous_held: bool, snapshot: Option<u64>) -> bool {
    if seq == 0 || previous_held {
        return true;
    }
    match (snapshot, seq.checked_sub(1)) {
        (Some(last), Some(previous)) => last == seq || last == previous,
        (_, _) => false,
    }
}

/// Whether a run that holds the row `seq` has no more rows than one start reads.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (seq < first_kept || seq - first_kept < limit),
))]
pub(super) const fn has_room(seq: u64, first_kept: u64, limit: u64) -> bool {
    match seq.checked_sub(first_kept) {
        Some(before) => before < limit,
        None => true,
    }
}
