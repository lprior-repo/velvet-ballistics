#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(flux, flux_rs::reflect)]
pub(crate) enum Position {
    WrongStep,
    WrongCount,
    CheckAdmission,
}

/// `pending` is false for an absent step as well as a non-pending one.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out is WrongStep <==> (!pending || pc != retry),
    out is WrongCount <==> (pending && pc == retry && attempts != states),
    out is CheckAdmission <==> (pending && pc == retry && attempts == states),
))]
#[cfg_attr(flux, flux_rs::sig(fn(pending: bool, pc: u16, retry: u16, attempts: usize, states: usize)
    -> Position[if pc != retry || !pending { Position::WrongStep }
        else if states != attempts { Position::WrongCount } else { Position::CheckAdmission }]))]
pub(crate) fn position(
    pending: bool,
    pc: u16,
    retry: u16,
    attempts: usize,
    states: usize,
) -> Position {
    if !pending || pc != retry {
        Position::WrongStep
    } else if attempts != states {
        Position::WrongCount
    } else {
        Position::CheckAdmission
    }
}
