#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(ok => ensures
    ok == (same_run && key == covered && key == journal_last && same_digest),
))]
#[cfg_attr(flux, flux_rs::sig(fn(same_run: bool, key: u64, covered: u64, journal_last: u64, same_digest: bool)
    -> bool[same_run && same_digest && key == covered && covered == journal_last]))]
pub(super) fn fits(
    same_run: bool,
    key: u64,
    covered: u64,
    journal_last: u64,
    same_digest: bool,
) -> bool {
    same_run && key == covered && key == journal_last && same_digest
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(cut => ensures
    index < len ==> cut == Some((index + 1) as usize),
    index >= len ==> cut.is_none(),
))]
#[cfg_attr(flux, flux_rs::sig(fn(index: usize, len: usize) -> Option<usize[index + 1]>[index < len]))]
pub(super) fn boundary(index: usize, len: usize) -> Option<usize> {
    if index < len {
        index.checked_add(1)
    } else {
        None
    }
}
