#[path = "../../crates/vb_storage/src/journal/replay/push_limit.rs"]
mod push_limit;

use push_limit::ReplayPushLimitDecision;
use vstd::prelude::*;

verus! {

/// Reads a journal of `rows` rows into memory. It never holds more rows than
/// the limit, and it refuses only a journal that is longer than the limit.
fn read_rows(rows: usize, limit: usize) -> (out: (usize, bool))
    ensures
        out.0 <= limit,
        out.1 == (rows <= limit),
        out.1 ==> out.0 == rows,
{
    let mut held: usize = 0;
    while held < rows
        invariant held <= rows, held <= limit,
        decreases rows - held,
    {
        match push_limit::push(held, limit) {
            ReplayPushLimitDecision::Accept { observed } => held = observed,
            ReplayPushLimitDecision::TooMany { .. } => return (held, false),
        }
    }
    (held, true)
}

}
