#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

// A bad route always rejects. An unknown kind rejects only before a control.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(next => ensures
    next == (if !valid { None } else if seen { Some(true) } else { kind }),
))]
pub(super) fn advance(seen: bool, valid: bool, kind: Option<bool>) -> Option<bool> {
    if !valid {
        return None;
    }
    if seen {
        return Some(true);
    }
    kind
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(needed => ensures
    !needed == (!symbol && !list && !object && !blob),
))]
pub(super) fn needs_store(symbol: bool, list: bool, object: bool, blob: bool) -> bool {
    symbol || list || object || blob
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(yes => ensures
    yes == (if routed { true } else { mandatory }),
))]
pub(super) fn selected(routed: bool, mandatory: bool) -> bool {
    routed || mandatory
}
