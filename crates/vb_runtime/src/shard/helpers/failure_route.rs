#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// What a failed action leads to.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Route {
    /// The action runs again as this attempt.
    Again(u16),
    Handler,
    RunFails,
}

/// Every failure has one route: the next attempt while there is one, then the
/// handler of the step, and the end of the run when it has none.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    next matches Some(attempt) ==> out == Route::Again(attempt),
    next is None ==> (out is Handler <==> handled) && (out is RunFails <==> !handled),
))]
pub(crate) const fn route(next: Option<u16>, handled: bool) -> Route {
    match next {
        Some(attempt) => Route::Again(attempt),
        None if handled => Route::Handler,
        None => Route::RunFails,
    }
}
