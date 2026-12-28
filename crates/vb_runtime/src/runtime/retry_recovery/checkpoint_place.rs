#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// What a retry checkpoint says about itself: the row before it and the attempt
/// that it starts.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Claim {
    pub(crate) prior: u64,
    pub(crate) attempt: u16,
}

/// What the journal says about it.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Record {
    pub(crate) same_run: bool,
    pub(crate) attempt: u16,
    pub(crate) at: u64,
    pub(crate) head: Option<u64>,
    /// The attempt that failed in the row before the checkpoint.
    pub(crate) failed: Option<u16>,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    Stands,
    OtherRun,
    OtherAttempt,
    PriorOverflow,
    OtherPrior,
    NextOverflow,
    OtherNext,
    Spent,
    AttemptUnderflow,
    NoFailure,
}

/// Whether the checkpoint is the one of this row, whatever came after it.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out is Stands <==> (record.same_run && claim.attempt == record.attempt
        && record.at == claim.prior + 1),
    out is OtherRun <==> !record.same_run,
    out is OtherAttempt <==> record.same_run && claim.attempt != record.attempt,
    out is OtherPrior ==> record.at != claim.prior + 1,
    out is Stands || out is OtherRun || out is OtherAttempt || out is PriorOverflow
        || out is OtherPrior,
))]
fn in_its_row(claim: Claim, record: Record) -> Place {
    if !record.same_run {
        return Place::OtherRun;
    }
    if claim.attempt != record.attempt {
        return Place::OtherAttempt;
    }
    match claim.prior.checked_add(1) {
        None => Place::PriorOverflow,
        Some(at) if at != record.at => Place::OtherPrior,
        Some(_) => Place::Stands,
    }
}

/// Whether the row before the checkpoint is the failure of the attempt before.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out is Stands <==> (claim.attempt >= 1
        && record.failed == Some((claim.attempt - 1) as u16)),
    out is Stands || out is AttemptUnderflow || out is NoFailure,
))]
fn after_failure(claim: Claim, record: Record) -> Place {
    match claim.attempt.checked_sub(1) {
        None => Place::AttemptUnderflow,
        Some(before) if record.failed == Some(before) => Place::Stands,
        Some(_) => Place::NoFailure,
    }
}

/// Whether a checkpoint anywhere in the journal started, or may start, the
/// attempt after the failure right before it.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out is Stands <==> (record.same_run && claim.attempt == record.attempt
        && record.at == claim.prior + 1
        && claim.attempt >= 1 && record.failed == Some((claim.attempt - 1) as u16)),
))]
pub(crate) fn belongs(claim: Claim, record: Record) -> Place {
    match in_its_row(claim, record) {
        Place::Stands => after_failure(claim, record),
        refusal => refusal,
    }
}

/// Whether a checkpoint may start its retry now: it is the newest row of its
/// run, directly after the failure of the attempt before it. `next` is the row
/// that the retry would write first.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out is Stands <==> (record.same_run && claim.attempt == record.attempt
        && record.at == claim.prior + 1 && next == record.at + 1
        && record.head == Some(record.at)
        && claim.attempt >= 1 && record.failed == Some((claim.attempt - 1) as u16)),
    out is Spent ==> record.head != Some(record.at),
))]
pub(crate) fn judge(claim: Claim, record: Record, next: u64) -> Place {
    let bound = in_its_row(claim, record);
    if !matches!(bound, Place::Stands) {
        return bound;
    }
    match record.at.checked_add(1) {
        None => return Place::NextOverflow,
        Some(expected) if expected != next => return Place::OtherNext,
        Some(_) => {}
    }
    if record.head != Some(record.at) {
        return Place::Spent;
    }
    after_failure(claim, record)
}
