#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Startup classification of one run from its group facts.
///
/// `Ok(None)`: never admitted; skipped, not visited, not charged.
/// `Ok(Some(live))`: admitted and visited; charged against the live budget only when `live`.
/// `Err(())`: admission reported without any event rows; startup refuses.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    !has_admission ==> out == Ok::<Option<bool>, ()>(None::<bool>),
    has_admission && !has_events ==> out is Err,
    has_admission && has_events ==> out == Ok::<Option<bool>, ()>(Some(!is_terminal)),
))]
pub(crate) const fn classify_startup_run(
    has_events: bool,
    has_admission: bool,
    is_terminal: bool,
) -> Result<Option<bool>, ()> {
    match (has_admission, has_events) {
        (false, _) => Ok(None),
        (true, false) => Err(()),
        (true, true) => Ok(Some(!is_terminal)),
    }
}
