// `crates/vb_runtime/src/ipc_refinement.rs:16-20, 24-26, 90-101`.
// DRIFT POLICY: This file MUST be regenerated from the production
//   - `StrictAdmissionRefinement` (struct)             <- crates/vb_runtime/src/ipc_refinement.rs:17-21
// Production `crates/vb_runtime/src/ipc_refinement.rs:17-21`
//     - `artifact_digest_matches: bool`               <- crates/vb_runtime/src/ipc_refinement.rs:18
//     - `run_id_matches: bool`                        <- crates/vb_runtime/src/ipc_refinement.rs:19
//     - `policy_matches: bool`                        <- crates/vb_runtime/src/ipc_refinement.rs:20
//   - `StrictAdmissionRefinement::is_refined`         <- crates/vb_runtime/src/ipc_refinement.rs:24-26
//   - `evidence_complete_projection`                  <- derived projection
//   - `strict_admission_refinement`                   <- crates/vb_runtime/src/ipc_refinement.rs:90-101
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

// at `crates/vb_runtime/src/ipc_refinement.rs:16-20`. All 3 production
#[derive(Clone, Copy)]
pub struct StrictAdmissionRefinement {
    pub artifact_digest_matches: bool,
    pub run_id_matches: bool,
    pub policy_matches: bool,
}


// `crates/vb_runtime/src/ipc_refinement.rs:24-26`.
#[verifier::external]
pub fn is_refined(r: &StrictAdmissionRefinement) -> bool {
    r.artifact_digest_matches && r.run_id_matches && r.policy_matches
}

#[verifier::external]
pub fn evidence_complete_projection(r: &StrictAdmissionRefinement) -> bool {
    r.run_id_matches && r.policy_matches
}

// `crates/vb_runtime/src/ipc_refinement.rs:90-101`.
#[verifier::external]
pub fn strict_admission_refinement(
    artifact_digest_matches: bool,
    run_id_matches: bool,
    policy_matches: bool,
) -> StrictAdmissionRefinement {
    StrictAdmissionRefinement {
        artifact_digest_matches,
        run_id_matches,
        policy_matches,
    }
}
