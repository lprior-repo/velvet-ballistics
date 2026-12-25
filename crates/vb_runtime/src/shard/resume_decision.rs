#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[cfg_attr(not(verus_keep_ghost), derive(Debug, PartialEq, Eq))]
#[derive(Clone, Copy)]
pub(crate) enum ResumeDecision {
    AlreadyRunning,
    NotResumable,
    AlreadySuspended,
    Drive,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if running {
        ResumeDecision::AlreadyRunning
    } else if !resumable || retry_owned {
        ResumeDecision::NotResumable
    } else if live_boundary {
        ResumeDecision::AlreadySuspended
    } else {
        ResumeDecision::Drive
    }),
))]
pub(crate) fn resume_decision(
    running: bool,
    resumable: bool,
    retry_owned: bool,
    live_boundary: bool,
) -> ResumeDecision {
    if running {
        ResumeDecision::AlreadyRunning
    } else if !resumable || retry_owned {
        ResumeDecision::NotResumable
    } else if live_boundary {
        ResumeDecision::AlreadySuspended
    } else {
        ResumeDecision::Drive
    }
}
