#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// What a watcher may see of the result of a run.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shown {
    Value,
    /// There is a value, and it may not be shown.
    Restricted,
    Nothing,
}

/// `clean` says whether the label of the result is free of any mark, if it has
/// a label. `plain` says whether the value is one that a watcher can take.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out is Value <==> clean == Some(true) && plain,
    out is Restricted <==> clean == Some(false),
))]
pub(crate) const fn of(clean: Option<bool>, plain: bool) -> Shown {
    match clean {
        Some(false) => Shown::Restricted,
        Some(true) if plain => Shown::Value,
        _ => Shown::Nothing,
    }
}
