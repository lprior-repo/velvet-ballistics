#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Nested checks are evaluated only after their parent succeeds. A failed
/// key never authorizes a row, even if the row is internally self-consistent.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (identity && content),
))]
pub(crate) const fn bound(identity: bool, content: bool) -> bool {
    identity && content
}
