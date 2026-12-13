//     at crates/vb_runtime/src/admission/parts/chunk_001_types_errors_traits.rs:1.
//     (crates/vb_storage/src/admission/proof.rs:63-78) forces gate_count 0,
// `prepare_compiled_artifact` (crates/vb_storage/src/admission/verification.rs:25-52) sets only
//     (crates/vb_runtime/src/admission/parts/chunk_003_stores.rs:59-76).
// `RunAdmission` at crates/vb_runtime/src/admission/parts/chunk_002_records.rs:2-13.
// `RunAdmission::new` crates/vb_runtime/src/admission/parts/chunk_002_records.rs:23-41;
// `submit_artifact_with_contracts` crates/vb_storage/src/admission.rs:51-59 performs no gate/flag
//     (crates/vb_storage/src/admission.rs:61-78), which owns the Strict tag
// `verify_accepted_artifact` (crates/vb_storage/src/admission/verification.rs:56-84) enforces the
// `verify_stored_artifact` (crates/vb_runtime/src/admission/registered_verification.rs:15-22).
// `verify_stored_artifact_detailed` crates/vb_runtime/src/admission/registered_verification.rs:24-49
//     crates/vb_storage/src/admission/payload_tag.rs:7-26.
use vstd::prelude::*;

verus! {

#[path = "extern_run_atomic_admission.rs"]
mod production;

// crates/vb_storage/src/admission.rs:61-78; the submit body remains unproved.
pub fn is_strict_accepted_artifact_tag(tag: production::PayloadTag) -> bool {
    production::is_strict_accepted_artifact_tag(tag)
}

pub fn classify_accepted_artifact(
    artifact: &production::AcceptedArtifact,
) -> production::PayloadTag {
    production::classify_accepted_artifact(artifact)
}

pub fn all_required_gates_accepted(
    gate_count: u8,
    all_required_gate_proofs_accepted: bool,
) -> bool {
    production::all_required_gates_accepted(gate_count, all_required_gate_proofs_accepted)
}

pub fn artifact_matches_header_and_source(
    artifact_digest_matches: bool,
    workflow_digest_matches: bool,
    proof_matches: bool,
    capability_set_matches: bool,
) -> bool {
    production::artifact_matches_header_and_source(
        artifact_digest_matches,
        workflow_digest_matches,
        proof_matches,
        capability_set_matches,
    )
}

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
    production::valid_commit_input(
        same_run,
        same_workflow,
        artifact_digest_matches,
        workflow_digest_matches,
        proof_matches,
        capability_set_matches,
        has_source,
        has_artifact,
        has_header,
        has_runtime_policy,
        has_capabilities,
    )
}

pub fn bind_accepted_at_seq(
    artifact_run: i64,
    event_run: i64,
    accepted_at_seq: i64,
    run_accepted_seq: i64,
) -> bool {
    production::bind_accepted_at_seq(artifact_run, event_run, accepted_at_seq, run_accepted_seq)
}

pub fn required_index_preconditions(
    committed: bool,
    status_points_to_run: bool,
    workflow_points_to_run: bool,
    action_points_to_run: bool,
) -> bool {
    production::required_index_preconditions(
        committed,
        status_points_to_run,
        workflow_points_to_run,
        action_points_to_run,
    )
}

pub assume_specification[ production::is_strict_accepted_artifact_tag ](
    tag: production::PayloadTag,
) -> (r: bool)
    ensures
        r == spec_strict_payload_is_accepted_artifact(
            match tag {
                production::PayloadTag::AcceptedArtifact => SpecPayloadTag::AcceptedArtifact,
                production::PayloadTag::RawWorkflowParts => SpecPayloadTag::RawWorkflowParts,
                production::PayloadTag::LegacyCompiledIr => SpecPayloadTag::LegacyCompiledIr,
                production::PayloadTag::Malformed => SpecPayloadTag::Malformed,
            },
        ),
;

pub assume_specification[ production::classify_accepted_artifact ](
    artifact: &production::AcceptedArtifact,
) -> (r: production::PayloadTag)
    ensures
        match r {
            production::PayloadTag::AcceptedArtifact => SpecPayloadTag::AcceptedArtifact,
            production::PayloadTag::RawWorkflowParts => SpecPayloadTag::RawWorkflowParts,
            production::PayloadTag::LegacyCompiledIr => SpecPayloadTag::LegacyCompiledIr,
            production::PayloadTag::Malformed => SpecPayloadTag::Malformed,
        } == spec_classify_accepted_artifact(
            SpecSchemaVersion {
                major: artifact.artifact_version.major,
                minor: artifact.artifact_version.minor,
                patch: artifact.artifact_version.patch,
            },
        ),
;

pub assume_specification[ production::all_required_gates_accepted ](
    gate_count: u8,
    all_required_gate_proofs_accepted: bool,
) -> (r: bool)
    ensures
        r == spec_all_required_gates_accepted(gate_count, all_required_gate_proofs_accepted),
;

pub assume_specification[ production::artifact_matches_header_and_source ](
    artifact_digest_matches: bool,
    workflow_digest_matches: bool,
    proof_matches: bool,
    capability_set_matches: bool,
) -> (r: bool)
    ensures
        r == spec_artifact_matches_header_and_source(
            artifact_digest_matches,
            workflow_digest_matches,
            proof_matches,
            capability_set_matches,
        ),
;

pub assume_specification[ production::valid_commit_input ](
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
) -> (r: bool)
    ensures
        r == spec_valid_commit_input(
            same_run,
            same_workflow,
            artifact_digest_matches,
            workflow_digest_matches,
            proof_matches,
            capability_set_matches,
            has_source,
            has_artifact,
            has_header,
            has_runtime_policy,
            has_capabilities,
        ),
;

pub assume_specification[ production::bind_accepted_at_seq ](
    artifact_run: i64,
    event_run: i64,
    accepted_at_seq: i64,
    run_accepted_seq: i64,
) -> (r: bool)
    ensures
        r == spec_bind_accepted_at_seq(
            artifact_run as int,
            event_run as int,
            accepted_at_seq as int,
            run_accepted_seq as int,
        ),
;

pub assume_specification[ production::required_index_preconditions ](
    committed: bool,
    status_points_to_run: bool,
    workflow_points_to_run: bool,
    action_points_to_run: bool,
) -> (r: bool)
    ensures
        r == spec_required_index_preconditions(
            committed,
            status_points_to_run,
            workflow_points_to_run,
            action_points_to_run,
        ),
;

pub enum SpecPayloadTag {
    AcceptedArtifact,
    RawWorkflowParts,
    LegacyCompiledIr,
    Malformed,
}

pub struct SpecSchemaVersion {
    pub major: u16,
    pub minor: u16,
    pub patch: u16,
}

pub const SPEC_CURRENT_IR_VERSION: SpecSchemaVersion = SpecSchemaVersion {
    major: 2,
    minor: 0,
    patch: 0,
};

pub const SPEC_LEGACY_IR_VERSION: SpecSchemaVersion = SpecSchemaVersion {
    major: 1,
    minor: 0,
    patch: 0,
};

pub enum SpecFailureCause {
    InvalidAcceptedArtifact,
    InconsistentAdmissionInput,
    BatchStageFailed,
    BatchCommitFailed,
    PartialVisibilityDetected,
    SequenceBindingFailed,
    StrictRawWorkflowPartsRejected,
    IndexDerivationFailed,
}

pub enum SpecAdmissionError {
    InvalidAcceptedArtifact,
    InconsistentAdmissionInput,
    BatchStageFailed,
    BatchCommitFailed,
    PartialVisibilityDetected,
    SequenceBindingFailed,
    StrictRawWorkflowPartsRejected,
    IndexDerivationFailed,
}

pub enum SpecAdmissionOutcome {
    Success,
    Err(SpecAdmissionError),
}

// (`verification_proof_core`, crates/vb_storage/src/admission/proof.rs:63-78).
pub const PREPARED_GATE_COUNT: u8 = 0;

// crates/vb_storage/src/admission/verification.rs:25-52). The legacy
// (crates/vb_runtime/src/admission/parts/chunk_003_stores.rs:59-76)
pub open spec fn spec_all_required_gates_accepted(
    gate_count: u8,
    all_required_gate_proofs_accepted: bool,
) -> bool {
    gate_count == PREPARED_GATE_COUNT && all_required_gate_proofs_accepted
}

pub open spec fn spec_artifact_matches_header_and_source(
    artifact_digest_matches: bool,
    workflow_digest_matches: bool,
    proof_matches: bool,
    capability_set_matches: bool,
) -> bool {
    &&& artifact_digest_matches
    &&& workflow_digest_matches
    &&& proof_matches
    &&& capability_set_matches
}

pub open spec fn spec_valid_commit_input(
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
    &&& same_run
    &&& same_workflow
    &&& spec_artifact_matches_header_and_source(
        artifact_digest_matches,
        workflow_digest_matches,
        proof_matches,
        capability_set_matches,
    )
    &&& has_source
    &&& has_artifact
    &&& has_header
    &&& has_runtime_policy
    &&& has_capabilities
}

pub open spec fn spec_bind_accepted_at_seq(
    artifact_run: int,
    event_run: int,
    accepted_at_seq: int,
    run_accepted_seq: int,
) -> bool {
    &&& artifact_run == event_run
    &&& accepted_at_seq > 0
    &&& accepted_at_seq == run_accepted_seq
}

pub open spec fn spec_strict_payload_is_accepted_artifact(tag: SpecPayloadTag) -> bool {
    match tag {
        SpecPayloadTag::AcceptedArtifact => true,
        SpecPayloadTag::RawWorkflowParts => false,
        SpecPayloadTag::LegacyCompiledIr => false,
        SpecPayloadTag::Malformed => false,
    }
}

pub open spec fn spec_classify_accepted_artifact(version: SpecSchemaVersion) -> SpecPayloadTag {
    if version == SPEC_CURRENT_IR_VERSION {
        SpecPayloadTag::AcceptedArtifact
    } else {
        SpecPayloadTag::LegacyCompiledIr
    }
}

pub open spec fn spec_required_index_preconditions(
    committed: bool,
    status_points_to_run: bool,
    workflow_points_to_run: bool,
    action_points_to_run: bool,
) -> bool {
    &&& committed
    &&& status_points_to_run
    &&& workflow_points_to_run
    &&& action_points_to_run
}

pub open spec fn spec_outcome_is_err(outcome: SpecAdmissionOutcome) -> bool {
    match outcome {
        SpecAdmissionOutcome::Success => false,
        SpecAdmissionOutcome::Err(_) => true,
    }
}

pub open spec fn spec_admission_outcome(cause: SpecFailureCause) -> SpecAdmissionOutcome {
    match cause {
        SpecFailureCause::InvalidAcceptedArtifact => SpecAdmissionOutcome::Err(
            SpecAdmissionError::InvalidAcceptedArtifact,
        ),
        SpecFailureCause::InconsistentAdmissionInput => SpecAdmissionOutcome::Err(
            SpecAdmissionError::InconsistentAdmissionInput,
        ),
        SpecFailureCause::BatchStageFailed => SpecAdmissionOutcome::Err(
            SpecAdmissionError::BatchStageFailed,
        ),
        SpecFailureCause::BatchCommitFailed => SpecAdmissionOutcome::Err(
            SpecAdmissionError::BatchCommitFailed,
        ),
        SpecFailureCause::PartialVisibilityDetected => SpecAdmissionOutcome::Err(
            SpecAdmissionError::PartialVisibilityDetected,
        ),
        SpecFailureCause::SequenceBindingFailed => SpecAdmissionOutcome::Err(
            SpecAdmissionError::SequenceBindingFailed,
        ),
        SpecFailureCause::StrictRawWorkflowPartsRejected => SpecAdmissionOutcome::Err(
            SpecAdmissionError::StrictRawWorkflowPartsRejected,
        ),
        SpecFailureCause::IndexDerivationFailed => SpecAdmissionOutcome::Err(
            SpecAdmissionError::IndexDerivationFailed,
        ),
    }
}

pub open spec fn spec_error_classifies_failure(
    cause: SpecFailureCause,
    error: SpecAdmissionError,
) -> bool {
    match cause {
        SpecFailureCause::InvalidAcceptedArtifact => matches!(error, SpecAdmissionError::InvalidAcceptedArtifact),
        SpecFailureCause::InconsistentAdmissionInput => matches!(error, SpecAdmissionError::InconsistentAdmissionInput),
        SpecFailureCause::BatchStageFailed => matches!(error, SpecAdmissionError::BatchStageFailed),
        SpecFailureCause::BatchCommitFailed => matches!(error, SpecAdmissionError::BatchCommitFailed),
        SpecFailureCause::PartialVisibilityDetected => matches!(error, SpecAdmissionError::PartialVisibilityDetected),
        SpecFailureCause::SequenceBindingFailed => matches!(error, SpecAdmissionError::SequenceBindingFailed),
        SpecFailureCause::StrictRawWorkflowPartsRejected => matches!(error, SpecAdmissionError::StrictRawWorkflowPartsRejected),
        SpecFailureCause::IndexDerivationFailed => matches!(error, SpecAdmissionError::IndexDerivationFailed),
    }
}

pub proof fn proof_valid_input_has_required_families(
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
)
    requires
        spec_valid_commit_input(
            same_run,
            same_workflow,
            artifact_digest_matches,
            workflow_digest_matches,
            proof_matches,
            capability_set_matches,
            has_source,
            has_artifact,
            has_header,
            has_runtime_policy,
            has_capabilities,
        ),
    ensures
        has_source,
        has_artifact,
        has_header,
        has_runtime_policy,
        has_capabilities,
{
    reveal(spec_valid_commit_input);
    assert(has_source);
    assert(has_artifact);
    assert(has_header);
    assert(has_runtime_policy);
    assert(has_capabilities);
}

pub proof fn proof_coherent_input_refs(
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
)
    requires
        spec_valid_commit_input(
            same_run,
            same_workflow,
            artifact_digest_matches,
            workflow_digest_matches,
            proof_matches,
            capability_set_matches,
            has_source,
            has_artifact,
            has_header,
            has_runtime_policy,
            has_capabilities,
        ),
    ensures
        same_run,
        same_workflow,
        spec_artifact_matches_header_and_source(
            artifact_digest_matches,
            workflow_digest_matches,
            proof_matches,
            capability_set_matches,
        ),
{
    reveal(spec_valid_commit_input);
    reveal(spec_artifact_matches_header_and_source);
    assert(same_run);
    assert(same_workflow);
    assert(artifact_digest_matches);
    assert(workflow_digest_matches);
    assert(proof_matches);
    assert(capability_set_matches);
}

pub proof fn proof_sequence_binding_preserves_truth(
    artifact_run: int,
    event_run: int,
    accepted_at_seq: int,
    run_accepted_seq: int,
)
    requires
        spec_bind_accepted_at_seq(artifact_run, event_run, accepted_at_seq, run_accepted_seq),
    ensures
        artifact_run == event_run,
        accepted_at_seq > 0,
        accepted_at_seq == run_accepted_seq,
{
    reveal(spec_bind_accepted_at_seq);
    assert(artifact_run == event_run);
    assert(accepted_at_seq > 0);
    assert(accepted_at_seq == run_accepted_seq);
}

pub proof fn proof_raw_workflow_parts_rejected()
    ensures
        !spec_strict_payload_is_accepted_artifact(SpecPayloadTag::RawWorkflowParts),
        !spec_strict_payload_is_accepted_artifact(SpecPayloadTag::LegacyCompiledIr),
        !spec_strict_payload_is_accepted_artifact(SpecPayloadTag::Malformed),
        spec_strict_payload_is_accepted_artifact(SpecPayloadTag::AcceptedArtifact),
{
    reveal(spec_strict_payload_is_accepted_artifact);
    assert(!spec_strict_payload_is_accepted_artifact(SpecPayloadTag::RawWorkflowParts));
    assert(!spec_strict_payload_is_accepted_artifact(SpecPayloadTag::LegacyCompiledIr));
    assert(!spec_strict_payload_is_accepted_artifact(SpecPayloadTag::Malformed));
    assert(spec_strict_payload_is_accepted_artifact(SpecPayloadTag::AcceptedArtifact));
}

pub proof fn proof_classify_current_version_accepted()
    ensures
        spec_classify_accepted_artifact(SPEC_CURRENT_IR_VERSION)
            == SpecPayloadTag::AcceptedArtifact,
{
    reveal(spec_classify_accepted_artifact);
    assert(spec_classify_accepted_artifact(SPEC_CURRENT_IR_VERSION)
        == SpecPayloadTag::AcceptedArtifact);
}

pub proof fn proof_classify_legacy_version_rejected()
    ensures
        spec_classify_accepted_artifact(SPEC_LEGACY_IR_VERSION) == SpecPayloadTag::LegacyCompiledIr,
{
    reveal(spec_classify_accepted_artifact);
    assert(spec_classify_accepted_artifact(SPEC_LEGACY_IR_VERSION)
        == SpecPayloadTag::LegacyCompiledIr);
}

pub proof fn proof_strict_accepts_only_classified_current(version: SpecSchemaVersion)
    ensures
        spec_strict_payload_is_accepted_artifact(spec_classify_accepted_artifact(version)) == (
        version == SPEC_CURRENT_IR_VERSION),
{
    reveal(spec_classify_accepted_artifact);
    reveal(spec_strict_payload_is_accepted_artifact);
    if version == SPEC_CURRENT_IR_VERSION {
        assert(spec_classify_accepted_artifact(version) == SpecPayloadTag::AcceptedArtifact);
        assert(spec_strict_payload_is_accepted_artifact(SpecPayloadTag::AcceptedArtifact));
    } else {
        assert(spec_classify_accepted_artifact(version) == SpecPayloadTag::LegacyCompiledIr);
        assert(!spec_strict_payload_is_accepted_artifact(SpecPayloadTag::LegacyCompiledIr));
    }
}

pub proof fn proof_index_precondition_decomposition(
    committed: bool,
    status_points_to_run: bool,
    workflow_points_to_run: bool,
    action_points_to_run: bool,
)
    requires
        spec_required_index_preconditions(
            committed,
            status_points_to_run,
            workflow_points_to_run,
            action_points_to_run,
        ),
    ensures
        committed,
        status_points_to_run,
        workflow_points_to_run,
        action_points_to_run,
{
    reveal(spec_required_index_preconditions);
    assert(committed);
    assert(status_points_to_run);
    assert(workflow_points_to_run);
    assert(action_points_to_run);
}

pub proof fn proof_error_taxonomy_exhaustive(cause: SpecFailureCause)
    ensures
        exists|error: SpecAdmissionError| spec_error_classifies_failure(cause, error),
        spec_outcome_is_err(spec_admission_outcome(cause)),
{
    reveal(spec_error_classifies_failure);
    reveal(spec_admission_outcome);
    reveal(spec_outcome_is_err);
    match cause {
        SpecFailureCause::InvalidAcceptedArtifact => {
            assert(spec_error_classifies_failure(
                cause,
                SpecAdmissionError::InvalidAcceptedArtifact,
            ));
        },
        SpecFailureCause::InconsistentAdmissionInput => {
            assert(spec_error_classifies_failure(
                cause,
                SpecAdmissionError::InconsistentAdmissionInput,
            ));
        },
        SpecFailureCause::BatchStageFailed => {
            assert(spec_error_classifies_failure(cause, SpecAdmissionError::BatchStageFailed));
        },
        SpecFailureCause::BatchCommitFailed => {
            assert(spec_error_classifies_failure(cause, SpecAdmissionError::BatchCommitFailed));
        },
        SpecFailureCause::PartialVisibilityDetected => {
            assert(spec_error_classifies_failure(
                cause,
                SpecAdmissionError::PartialVisibilityDetected,
            ));
        },
        SpecFailureCause::SequenceBindingFailed => {
            assert(spec_error_classifies_failure(cause, SpecAdmissionError::SequenceBindingFailed));
        },
        SpecFailureCause::StrictRawWorkflowPartsRejected => {
            assert(spec_error_classifies_failure(
                cause,
                SpecAdmissionError::StrictRawWorkflowPartsRejected,
            ));
        },
        SpecFailureCause::IndexDerivationFailed => {
            assert(spec_error_classifies_failure(cause, SpecAdmissionError::IndexDerivationFailed));
        },
    }
}

pub proof fn proof_legacy_fifteen_gate_count_denied()
    ensures
        !spec_all_required_gates_accepted(15, true),
{
    reveal(spec_all_required_gates_accepted);
    assert(PREPARED_GATE_COUNT == 0);
    assert(!spec_all_required_gates_accepted(15, true));
}

pub proof fn proof_prepared_gate_count_accepted()
    ensures
        spec_all_required_gates_accepted(0, true),
{
    reveal(spec_all_required_gates_accepted);
    assert(PREPARED_GATE_COUNT == 0);
    assert(spec_all_required_gates_accepted(0, true));
}

fn main() {
}

}
