#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// What an answer to a gate finds.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Found {
    Open,
    /// A gate of this number is open, but of the other kind.
    OtherKind,
    NotOpen,
    OtherRun,
    /// The run of the gate is no longer held here.
    RunGone,
}

/// Whether an answer of `run` may decide the gate that it names. `gate_run` is
/// the run of the open gate of the right kind.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out is Open <==> !other_kind && gate_run == Some(run) && run_held,
    out is OtherKind <==> other_kind,
    out is NotOpen <==> !other_kind && gate_run is None,
    out is RunGone ==> gate_run == Some(run),
))]
pub(crate) const fn find(
    other_kind: bool,
    gate_run: Option<u64>,
    run: u64,
    run_held: bool,
) -> Found {
    if other_kind {
        return Found::OtherKind;
    }
    match gate_run {
        None => Found::NotOpen,
        Some(owner) if owner != run => Found::OtherRun,
        Some(_) if !run_held => Found::RunGone,
        Some(_) => Found::Open,
    }
}

/// Whether a time that a caller names lies after the clock.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (named_ms > clock_ms)))]
pub(crate) const fn from_future(named_ms: u64, clock_ms: u64) -> bool {
    named_ms > clock_ms
}

/// Whether this person may answer. `is_delegate` compares them with the person
/// the gate was handed to, if it was handed to anyone.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (is_delegate != Some(false)),
))]
pub(crate) const fn may_answer(is_delegate: Option<bool>) -> bool {
    !matches!(is_delegate, Some(false))
}
