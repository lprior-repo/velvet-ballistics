#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Done takes precedence even for aliased targets. None leaves the caller's
/// existing mismatch policy intact (reject for for-each, fall back for reduce).
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out == Some(false)) == done,
    (out == Some(true)) == (body && !done),
    (out is None) == (!body && !done),
))]
pub(super) const fn iteration(done: bool, body: bool) -> Option<bool> {
    if done {
        Some(false)
    } else if body {
        Some(true)
    } else {
        None
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (present && !duplicate)))]
pub(super) const fn emit(present: bool, duplicate: bool) -> bool {
    present && !duplicate
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (!action && !ask)))]
pub(super) const fn local(action: bool, ask: bool) -> bool {
    !(action || ask)
}
