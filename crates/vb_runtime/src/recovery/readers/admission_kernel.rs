#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// How many admission rows a run has.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[cfg_attr(
    not(verus_keep_ghost),
    derive(Default, serde::Serialize, serde::Deserialize)
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Admissions {
    #[cfg_attr(not(verus_keep_ghost), default)]
    None,
    One,
    Many,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if before is None { Admissions::One } else { Admissions::Many }),
))]
pub(super) const fn one_more(before: Admissions) -> Admissions {
    match before {
        Admissions::None => Admissions::One,
        Admissions::One | Admissions::Many => Admissions::Many,
    }
}

/// A run with two admissions has none that can be trusted.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (rows is One)))]
pub(super) const fn is_sole(rows: Admissions) -> bool {
    matches!(rows, Admissions::One)
}
