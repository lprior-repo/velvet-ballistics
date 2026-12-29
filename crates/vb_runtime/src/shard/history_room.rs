#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Rows of one served piece of work around the evidence of its drive: the outcome of
/// an action or a question in front of it and the ticket, timer and deadline behind it.
pub(crate) const ROWS_AROUND_A_DRIVE: u64 = 16;

/// Rows that end a run, whatever state it is in: a decision or an abandoned action, the
/// ending and the retry checkpoint.
pub(crate) const ENDING_ROWS: u64 = 4;

/// Whether a run with `held` rows may be served once more. What that writes, and then the
/// ending, still fit in what one start reads.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (held + serving + ending <= limit),
))]
#[cfg_attr(flux, flux_rs::sig(fn(held: u64, serving: u64, ending: u64, limit: u64) -> bool[held + serving + ending <= limit]))]
pub(crate) const fn may_serve(held: u64, serving: u64, ending: u64, limit: u64) -> bool {
    match limit.checked_sub(held) {
        Some(left) => match left.checked_sub(ending) {
            Some(usable) => serving <= usable,
            None => false,
        },
        None => false,
    }
}
