//      mirror of `crates/vb_runtime/src/ipc_refinement.rs:16-27,90-101`
// `StrictAdmissionRefinement` at crates/vb_runtime/src/ipc_refinement.rs:16-20.
//     crates/vb_runtime/src/ipc_refinement.rs:24-26.
//     at crates/vb_runtime/src/ipc_refinement.rs:90-101. The exec
use vstd::prelude::*;

verus! {

#[path = "extern_ipc_strict_admission.rs"]
mod production;

pub use production::{
    StrictAdmissionRefinement,
    evidence_complete_projection,
    is_refined,
    strict_admission_refinement,
};

pub open spec fn strict_admission_witness(
    has_required_evidence: bool,
    digest_matches: bool,
) -> bool {
    has_required_evidence && digest_matches
}

pub open spec fn reject_missing_evidence_witness(
    has_required_evidence: bool,
    digest_matches: bool,
) -> bool {
    !strict_admission_witness(has_required_evidence, digest_matches)
}

pub open spec fn production_is_refined_spec(r: StrictAdmissionRefinement) -> bool {
    r.artifact_digest_matches && r.run_id_matches && r.policy_matches
}

pub open spec fn production_evidence_complete_spec(r: StrictAdmissionRefinement) -> bool {
    r.run_id_matches && r.policy_matches
}

pub open spec fn production_digest_matches_spec(r: StrictAdmissionRefinement) -> bool {
    r.artifact_digest_matches
}

pub open spec fn strict_admission_witness_production(r: StrictAdmissionRefinement) -> bool {
    r.artifact_digest_matches && r.run_id_matches && r.policy_matches
}

pub open spec fn reject_missing_evidence_witness_production(r: StrictAdmissionRefinement) -> bool {
    !(r.artifact_digest_matches && r.run_id_matches && r.policy_matches)
}

pub assume_specification[ production::is_refined ](r: &StrictAdmissionRefinement) -> (result: bool)
    ensures
        result == production_is_refined_spec(*r),
        result == strict_admission_witness_production(*r),
;

pub assume_specification[ production::evidence_complete_projection ](
    r: &StrictAdmissionRefinement,
) -> (result: bool)
    ensures
        result == production_evidence_complete_spec(*r),
;

pub assume_specification[ production::strict_admission_refinement ](
    artifact_digest_matches: bool,
    run_id_matches: bool,
    policy_matches: bool,
) -> (result: StrictAdmissionRefinement)
    ensures
        result.artifact_digest_matches == artifact_digest_matches,
        result.run_id_matches == run_id_matches,
        result.policy_matches == policy_matches,
;

pub exec fn exec_is_refined(r: &StrictAdmissionRefinement) -> (result: bool)
    ensures
        result == strict_admission_witness_production(*r),
{
    is_refined(r)
}

pub exec fn exec_evidence_complete_projection(r: &StrictAdmissionRefinement) -> (result: bool)
    ensures
        result == production_evidence_complete_spec(*r),
{
    evidence_complete_projection(r)
}

pub exec fn exec_strict_admission_refinement(
    artifact_digest_matches: bool,
    run_id_matches: bool,
    policy_matches: bool,
) -> (result: StrictAdmissionRefinement)
    ensures
        result.artifact_digest_matches == artifact_digest_matches,
        result.run_id_matches == run_id_matches,
        result.policy_matches == policy_matches,
{
    strict_admission_refinement(artifact_digest_matches, run_id_matches, policy_matches)
}

pub proof fn strict_admission_requires_required_gates(r: StrictAdmissionRefinement)
    requires
        strict_admission_witness_production(r),
    ensures
        production_evidence_complete_spec(r),
        production_digest_matches_spec(r),
{
    let refined = production_is_refined_spec(r);
    assert(refined == production_evidence_complete_spec(r) && production_digest_matches_spec(r));
    assert(strict_admission_witness_production(r) == refined);
}

pub proof fn reject_missing_evidence(r: StrictAdmissionRefinement)
    requires
        !production_evidence_complete_spec(r),
    ensures
        reject_missing_evidence_witness_production(r),
{
}

pub proof fn reject_digest_mismatch(r: StrictAdmissionRefinement)
    requires
        !production_digest_matches_spec(r),
    ensures
        reject_missing_evidence_witness_production(r),
{
}

pub proof fn digest_agreement_preserved(r: StrictAdmissionRefinement)
    requires
        strict_admission_witness_production(r),
        production_digest_matches_spec(r),
    ensures
        strict_admission_witness_production(r),
        production_digest_matches_spec(r),
{
}

}
fn main() {}
