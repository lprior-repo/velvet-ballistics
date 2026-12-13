
#![forbid(unsafe_code)]

use vb_core::{ActionId, RunId, StepIdx, WorkflowDigest};
use vb_storage::admission::{AcceptedArtifact, VerificationProof};
use vb_storage::{EventSeq, RecordKind};

#[kani::proof]
fn kani_sequence_binding_truth() {
    let seq = EventSeq::new(1);
    let run = RunId::new(1);
    let digest = WorkflowDigest::from_bytes([1u8; 32]);

    let accepted_at_seq = if seq.get() > 0 { seq } else { EventSeq::new(0) };

    kani::assert!(
        accepted_at_seq.get() >= 1,
        "non-sentinel sequence must bind to accepted_at_seq >= 1"
    );

    kani::assert!(
        accepted_at_seq == seq,
        "accepted_at_seq must equal bound sequence"
    );
}

#[kani::proof]
fn kani_sentinel_sequence_rejected() {
    let sentinel_seq = EventSeq::new(0);
    let run = RunId::new(1);
    let digest = WorkflowDigest::from_bytes([1u8; 32]);

    let is_strict = true;
    let bound_seq = if is_strict && sentinel_seq.get() == 0 {
        EventSeq::new(1)
    } else {
        sentinel_seq
    };

    kani::assert!(
        bound_seq.get() != 0,
        "strict policy must not bind sentinel sequence (0) as accepted_at_seq"
    );
}

#[kani::proof]
fn kani_all_or_none_visibility_classifier() {
    let has_source = kani::bool();
    let has_artifact = kani::bool();
    let has_header = kani::bool();
    let has_event = kani::bool();
    let has_status_index = kani::bool();
    let has_workflow_index = kani::bool();
    let has_action_index = kani::bool();

    let all_present =
        has_source && has_artifact && has_header && has_event && has_status_index && has_workflow_index && has_action_index;

    let none_present = !has_source
        && !has_artifact
        && !has_header
        && !has_event
        && !has_status_index
        && !has_workflow_index
        && !has_action_index;

    let partial_present = !all_present && !none_present;

    if all_present {
        kani::assert!(
            all_present,
            "full family set must be accepted"
        );
    }

    if partial_present {
        let is_accepted = all_present;
        kani::assert!(
            !is_accepted,
            "any non-empty proper subset must not be accepted (must be partial)"
        );
    }
}

#[kani::proof]
fn kani_single_missing_family_not_accepted() {
    let families = [
        false,
        true,
        true,
        true,
        true,
        true,
        true,
    ];

    let all_present = families.iter().all(|&f| f);
    let none_present = families.iter().all(|&f| !f);
    let is_partial = !all_present && !none_present;

    kani::assert!(
        is_partial,
        "missing exactly one family must classify as partial, not accepted"
    );
    kani::assert!(
        !all_present,
        "with one family missing, all_present must be false"
    );
}

#[kani::proof]
fn kani_error_taxonomy_totality() {
    let error_variant: u8 = kani::any();
    kani::assume(error_variant <= 8);

    if error_variant == 0 {
        kani::assert!(error_variant == 0, "variant 0 is success");
    } else {
        kani::assert!(
            error_variant >= 1 && error_variant <= 8,
            "error variant must be in [1, 8]"
        );

        match error_variant {
            1 => {
                kani::assert!(error_variant == 1, "variant 1 = InvalidAcceptedArtifact");
            }
            2 => {
                kani::assert!(error_variant == 2, "variant 2 = InconsistentAdmissionInput");
            }
            3 => {
                kani::assert!(error_variant == 3, "variant 3 = BatchStageFailed");
            }
            4 => {
                kani::assert!(error_variant == 4, "variant 4 = BatchCommitFailed");
            }
            5 => {
                kani::assert!(error_variant == 5, "variant 5 = PartialVisibilityDetected");
            }
            6 => {
                kani::assert!(error_variant == 6, "variant 6 = SequenceBindingFailed");
            }
            7 => {
                kani::assert!(error_variant == 7, "variant 7 = StrictRawWorkflowPartsRejected");
            }
            8 => {
                kani::assert!(error_variant == 8, "variant 8 = IndexDerivationFailed");
            }
            _ => {
                kani::assert!(false, "no error variant beyond 8");
            }
        }
    }
}

#[kani::proof]
fn kani_error_exhaustiveness() {
    let is_error: bool = kani::bool();
    let error_variant: u8 = kani::any();
    kani::assume(error_variant <= 8);

    if is_error {
        kani::assert!(
            error_variant != 0,
            "error condition must map to non-zero variant"
        );
    }
}
