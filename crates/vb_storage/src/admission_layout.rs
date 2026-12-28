#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) enum Layout {
    Legacy,
    Bound,
    Pinned,
    Both,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out is Legacy) == (!input && !policy),
    (out is Bound) == (input && !policy),
    (out is Pinned) == (!input && policy),
    (out is Both) == (input && policy),
))]
pub(crate) const fn layout(input: bool, policy: bool) -> Layout {
    match (input, policy) {
        (false, false) => Layout::Legacy,
        (true, false) => Layout::Bound,
        (false, true) => Layout::Pinned,
        (true, true) => Layout::Both,
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out.0 == (kind is Bound || kind is Both),
    out.1 == (kind is Pinned || kind is Both),
))]
pub(crate) const fn fields(kind: Layout) -> (bool, bool) {
    (
        matches!(kind, Layout::Bound | Layout::Both),
        matches!(kind, Layout::Pinned | Layout::Both),
    )
}
