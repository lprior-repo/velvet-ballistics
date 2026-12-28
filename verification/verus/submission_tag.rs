#[path = "../../crates/vb_storage/src/admission/submission_tag.rs"]
mod submission_tag;

use vstd::prelude::*;

verus! {

pub fn classify_then_submit(major: bool, minor: bool, patch: bool) -> (allowed: (bool, bool))
    ensures allowed.0 == (major && minor && patch), allowed.1,
{
    let accepted = submission_tag::current(major, minor, patch);
    (submission_tag::publish(true, accepted), submission_tag::publish(false, accepted))
}

} // verus!
