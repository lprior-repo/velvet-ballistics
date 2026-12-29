#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

// A suffix may start at any sequence number. Only the header requires zero.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(ok => ensures
    ok == (same_run && match previous {
        None => true,
        Some(last) => seq as int == last as int + 1,
    }),
))]
pub(super) fn follows(same_run: bool, previous: Option<u64>, seq: u64) -> bool {
    same_run
        && match previous {
            None => true,
            Some(last) => last.checked_add(1) == Some(seq),
        }
}
