// crates/vb_storage/src/admission.rs:51-59 performs no gate/flag
// (crates/vb_storage/src/admission.rs:61-78) which owns the Strict tag
// `verification_proof_core` at crates/vb_storage/src/admission/proof.rs:63-78,
// `prepare_compiled_artifact` crates/vb_storage/src/admission/verification.rs:25-52), and the
// crates/vb_storage/src/admission/payload_tag.rs:7-26).
#![forbid(unsafe_code)]
#![allow(dead_code)]

use vstd::prelude::*;

#[path = "production_inner/accepted_run_atomic_admission_production.rs"]
pub mod prod;

verus! {

pub use prod::{
    all_required_gates_accepted,
    artifact_matches_header_and_source,
    bind_accepted_at_seq,
    classify_accepted_artifact,
    is_strict_accepted_artifact_tag,
    required_index_preconditions,
    valid_commit_input,
    AcceptedArtifact,
    CURRENT_IR_VERSION,
    PayloadTag,
    SchemaVersion,
};

}
