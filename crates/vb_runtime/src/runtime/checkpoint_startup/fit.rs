#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(ok => ensures
    ok == (same_run && key == covered && key == journal_last && same_digest),
))]
pub(super) fn fits(
    same_run: bool,
    key: u64,
    covered: u64,
    journal_last: u64,
    same_digest: bool,
) -> bool {
    same_run && key == covered && key == journal_last && same_digest
}
