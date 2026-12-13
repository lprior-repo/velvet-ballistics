//     (crates/vb_runtime/src/admission/parts/chunk_001_types_errors_traits.rs:1)
//     (crates/vb_storage/src/admission.rs:51-59, unproved submit context)
//     (crates/vb_storage/src/admission.rs:61-78, unproved Strict check/issuance/readback context)
//     (crates/vb_storage/src/admission/payload_tag.rs:7-26)
// (crates/vb_storage/src/admission/proof.rs:63-78), which forces
// (crates/vb_storage/src/admission/verification.rs:25-52), which sets
// (crates/vb_storage/src/admission/verification.rs:61-108) enforces the
// (crates/vb_runtime/src/admission/registered_verification.rs:15-22).
// crates/vb_runtime/src/admission/registered_verification.rs:24-49
// (crates/vb_runtime/src/admission/parts/chunk_003_stores.rs:59-76),
// DRIFT POLICY: `crates/vb_storage/src/admission/payload_tag.rs:7-26`
//   - `REQUIRED_GATE_COUNT` (= 15)
//     <- crates/vb_runtime/src/admission/parts/chunk_001_types_errors_traits.rs:1
//   - `submit_artifact_with_contracts` (unproved context, not mirrored)
//     <- crates/vb_storage/src/admission.rs:51-59
//   - `submit_prepared_artifact` (unproved context, not mirrored)
//     <- crates/vb_storage/src/admission.rs:61-78
//   - `PayloadTag`, `classify_accepted_artifact`, `is_strict_accepted_artifact_tag`
//     <- crates/vb_storage/src/admission/payload_tag.rs:7-26
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

// crates/vb_runtime/src/admission/parts/chunk_001_types_errors_traits.rs:1
// `verification_proof_core` at crates/vb_storage/src/admission/proof.rs:63-78.

use vstd::prelude::*;

verus! {

// Production `crates/vb_storage/src/admission/payload_tag.rs:7-12`
#[derive(Clone, Copy)]
pub enum PayloadTag {
    AcceptedArtifact,
    RawWorkflowParts,
    LegacyCompiledIr,
    Malformed,
}

#[derive(Clone, Copy)]
pub struct SchemaVersion {
    pub major: u16,
    pub minor: u16,
    pub patch: u16,
}

pub const CURRENT_IR_VERSION: SchemaVersion = SchemaVersion { major: 2, minor: 0, patch: 0 };

pub struct AcceptedArtifact {
    pub artifact_version: SchemaVersion,
}

// Production `crates/vb_storage/src/admission/payload_tag.rs:15-21`
#[verifier::external]
pub fn classify_accepted_artifact(artifact: &AcceptedArtifact) -> PayloadTag {
    if artifact.artifact_version.major == CURRENT_IR_VERSION.major
        && artifact.artifact_version.minor == CURRENT_IR_VERSION.minor
        && artifact.artifact_version.patch == CURRENT_IR_VERSION.patch {
        PayloadTag::AcceptedArtifact
    } else {
        PayloadTag::LegacyCompiledIr
    }
}

// Production `crates/vb_storage/src/admission/payload_tag.rs:24-26`
#[verifier::external]
pub fn is_strict_accepted_artifact_tag(tag: PayloadTag) -> bool {
    matches!(tag, PayloadTag::AcceptedArtifact)
}

// crates/vb_storage/src/admission/proof.rs:63-78); the bool is the
// crates/vb_storage/src/admission/verification.rs:25-52). The legacy
// (crates/vb_runtime/src/admission/parts/chunk_003_stores.rs:59-76)
#[verifier::external]
pub fn all_required_gates_accepted(
    gate_count: u8,
    all_required_gate_proofs_accepted: bool,
) -> bool {
    gate_count == 0 && all_required_gate_proofs_accepted
}

#[verifier::external]
pub fn artifact_matches_header_and_source(
    artifact_digest_matches: bool,
    workflow_digest_matches: bool,
    proof_matches: bool,
    capability_set_matches: bool,
) -> bool {
    artifact_digest_matches && workflow_digest_matches && proof_matches && capability_set_matches
}

#[verifier::external]
pub fn valid_commit_input(
    same_run: bool,
    same_workflow: bool,
    artifact_digest_matches: bool,
    workflow_digest_matches: bool,
    proof_matches: bool,
    capability_set_matches: bool,
    has_source: bool,
    has_artifact: bool,
    has_header: bool,
    has_runtime_policy: bool,
    has_capabilities: bool,
) -> bool {
    same_run && same_workflow && artifact_matches_header_and_source(
        artifact_digest_matches,
        workflow_digest_matches,
        proof_matches,
        capability_set_matches,
    ) && has_source && has_artifact && has_header && has_runtime_policy && has_capabilities
}

#[verifier::external]
pub fn bind_accepted_at_seq(
    artifact_run: i64,
    event_run: i64,
    accepted_at_seq: i64,
    run_accepted_seq: i64,
) -> bool {
    artifact_run == event_run && accepted_at_seq > 0 && accepted_at_seq == run_accepted_seq
}

#[verifier::external]
pub fn required_index_preconditions(
    committed: bool,
    status_points_to_run: bool,
    workflow_points_to_run: bool,
    action_points_to_run: bool,
) -> bool {
    committed && status_points_to_run && workflow_points_to_run && action_points_to_run
}

}
