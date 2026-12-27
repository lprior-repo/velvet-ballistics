#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Settlement {
    Applied,
    Refused,
    /// The command was refused, and the run it named is over for good.
    RunEnded,
    Stop,
}

/// A delivery that was acknowledged before it ran may be dropped only when it
/// was refused before anything reached the journal, or when what reached the
/// journal is the complete end of its run.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out == Settlement::Applied) == !failed,
    (out == Settlement::Refused) == (failed && refusal && before == after),
    (out == Settlement::RunEnded) == (failed && refusal && before != after && ended),
    (out == Settlement::Stop) == (failed && !(refusal && (before == after || ended))),
))]
pub(super) const fn settle(
    failed: bool,
    refusal: bool,
    before: u64,
    after: u64,
    ended: bool,
) -> Settlement {
    if !failed {
        Settlement::Applied
    } else if refusal && before == after {
        Settlement::Refused
    } else if refusal && ended {
        Settlement::RunEnded
    } else {
        Settlement::Stop
    }
}

/// What a client that asks for a run to be cancelled is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) enum CancelRequest {
    Queue,
    AlreadyOver,
    Unknown,
}

/// A cancel is queued only for a run it can still stop: one that is live, or one
/// whose submission is still queued. Any other queued command for the run is no
/// reason to queue more.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out == CancelRequest::Queue) == (live || submission_queued),
    (out == CancelRequest::AlreadyOver) == (!live && !submission_queued && over),
    (out == CancelRequest::Unknown) == (!live && !submission_queued && !over),
))]
pub(super) const fn cancel_request(
    live: bool,
    submission_queued: bool,
    over: bool,
) -> CancelRequest {
    if live || submission_queued {
        CancelRequest::Queue
    } else if over {
        CancelRequest::AlreadyOver
    } else {
        CancelRequest::Unknown
    }
}
