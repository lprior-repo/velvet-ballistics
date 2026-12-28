#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// An error handler node at `wrapper` answers for itself and for its body,
/// and for no other step.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (failed == wrapper || failed == body),
))]
pub(super) const fn answers_for(wrapper: u16, body: u16, failed: u16) -> bool {
    failed == wrapper || failed == body
}
