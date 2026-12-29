#[path = "../../crates/vb_runtime/src/admission/decision.rs"]
mod decision;

use vstd::prelude::*;

verus! {

pub struct Artifact {
    pub is_requested: bool,
    pub source_is_requested: bool,
    pub proof_names_it: bool,
    pub accepted_at: u64,
}

/// The decisions of `admit_strict_artifact_run`, in its order. The caller has
/// found every required capability among the grants, and both counts are counts
/// of distinct capabilities. An admitted run then holds exactly the
/// capabilities that its artifact requires.
pub fn admit_run(
    artifact: Artifact,
    floor: u64,
    Ghost(required): Ghost<Set<int>>,
    Ghost(granted): Ghost<Set<int>>,
    required_count: usize,
    granted_count: usize,
) -> (admitted: bool)
    requires
        required.subset_of(granted),
        required.finite(),
        granted.finite(),
        required.len() == required_count,
        granted.len() == granted_count,
    ensures
        admitted ==> granted =~= required,
        admitted ==> artifact.proof_names_it && artifact.accepted_at >= floor,
        admitted ==> artifact.is_requested || artifact.source_is_requested,
        admitted == (granted =~= required && artifact.accepted_at >= floor && artifact.proof_names_it
            && (artifact.is_requested || artifact.source_is_requested)),
{
    proof {
        if required.len() == granted.len() {
            assert(required.subset_of(granted));
            assert(required.len() == granted.len());
            vstd::set_lib::lemma_subset_equality(required, granted);
        }
    }
    let digests = decision::digests(
        artifact.is_requested,
        artifact.source_is_requested,
        artifact.proof_names_it,
    );
    match digests {
        decision::DigestVerdict::Match => {},
        _ => return false,
    }
    decision::certificate_is_current(artifact.accepted_at, floor)
        && decision::grants_nothing_extra(required_count, granted_count)
}

}
