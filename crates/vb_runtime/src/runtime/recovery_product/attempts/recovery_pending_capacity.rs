#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// The source is selected only after the workflow and any required slot read
/// succeed. A missing or ill-typed required slot is never a default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Source {
    Inline(u16),
    Slot(i64),
    Default,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (match source {
        Source::Inline(maximum) => capacity == maximum,
        Source::Slot(value) => 1 <= value <= u16::MAX && value as int == capacity as int,
        Source::Default => capacity == 1,
    }),
))]
pub(super) fn permits(capacity: u16, source: Source) -> bool {
    match source {
        Source::Inline(maximum) => maximum == capacity,
        Source::Slot(value) => {
            capacity != 0 && matches!(u16::try_from(value), Ok(n) if n == capacity)
        }
        Source::Default => 1 == capacity,
    }
}
