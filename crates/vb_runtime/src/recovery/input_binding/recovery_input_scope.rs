#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Only budgeted admissions supply a pair of binding facts.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (budget == Some((true, true))),
))]
pub(super) const fn bound(budget: Option<(bool, bool)>) -> bool {
    matches!(budget, Some((true, true)))
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Rejection {
    Missing,
    WrongRun,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out == Err::<T, Rejection>(Rejection::Missing)) == row.is_none(),
    (out == Err::<T, Rejection>(Rejection::WrongRun)) == (row.is_some() && row.unwrap().0 != run),
    row.is_some() && row.unwrap().0 == run ==> out == Ok::<T, Rejection>(row.unwrap().1),
))]
pub(super) fn current<T>(row: Option<(u64, T)>, run: u64) -> Result<T, Rejection> {
    match row {
        None => Err(Rejection::Missing),
        Some((owner, value)) if owner == run => Ok(value),
        Some(_) => Err(Rejection::WrongRun),
    }
}

/// Recover the marker itself, never a default when a declaration is absent.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if slot < declarations@.len() { declarations@[slot as int] } else { None }),
))]
pub(super) fn marker<T: Copy>(declarations: &[Option<T>], slot: usize) -> Option<T> {
    match declarations.get(slot) {
        Some(entry) => *entry,
        None => None,
    }
}
