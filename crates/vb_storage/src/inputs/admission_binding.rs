#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Both record formats require a pinned budget admission for this exact input.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (record == admitted && same_artifact && same_input),
))]
pub(super) const fn matches_record(
    record: u64,
    admitted: u64,
    same_artifact: bool,
    same_input: bool,
) -> bool {
    record == admitted && same_artifact && same_input
}
