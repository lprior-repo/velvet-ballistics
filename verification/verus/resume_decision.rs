#[path = "../../crates/vb_runtime/src/shard/resume_decision.rs"]
mod resume_decision;

use resume_decision::ResumeDecision;
use vstd::prelude::*;

verus! {

fn decide(running: bool, resumable: bool, retry_owned: bool, live_boundary: bool) -> (out: ResumeDecision)
    ensures
        out == ResumeDecision::AlreadyRunning <==> running,
        out == ResumeDecision::NotResumable <==> (!running && (!resumable || retry_owned)),
        out == ResumeDecision::AlreadySuspended <==> (!running && resumable && !retry_owned && live_boundary),
        out == ResumeDecision::Drive <==> (!running && resumable && !retry_owned && !live_boundary),
{
    resume_decision::resume_decision(running, resumable, retry_owned, live_boundary)
}

// A live suspension is never driven again: no journal write and no new authority.
fn live_suspension_is_never_driven(resumable: bool, retry_owned: bool) -> (out: ResumeDecision)
    ensures
        out != ResumeDecision::Drive,
        out == ResumeDecision::AlreadySuspended || out == ResumeDecision::NotResumable,
{
    resume_decision::resume_decision(false, resumable, retry_owned, true)
}

}
