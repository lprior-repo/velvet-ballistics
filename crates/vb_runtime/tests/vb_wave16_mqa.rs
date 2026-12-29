#![forbid(unsafe_code)]
#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::get_first,
    clippy::indexing_slicing
)]

use vb_core::action::{
    ActionContract, ActionName, ActionTicket, Idempotency, RetrySafety, SideEffect,
};
use vb_core::capability::{Capability, CapabilitySet};
use vb_core::ids::{ActionId, RunId, SeqNo, StepIdx, WorkflowDigest};
use vb_core::policy::RuntimePolicy;
use vb_runtime::action::ActionRegistry;
use vb_runtime::action_queue::{BackpressureWarning, BoundedActionCompletionQueue};
use vb_runtime::admission::{
    AcceptedArtifactStore, AdmissionError, ArtifactEnvelopeError,
    admit_artifact_run_with_certificate_floor,
};
use vb_storage::EventSeq;
use vb_storage::admission::AcceptedArtifact;

#[macro_use]
#[path = "../../vb_storage/src/test_assertions.rs"]
mod test_assertions;
use test_assertions::TestResult;

#[path = "support/verified_artifact.rs"]
mod verified_artifact;
use verified_artifact::accepted_artifact_with_caps;

struct FixedAcceptedStore {
    artifact: AcceptedArtifact,
}

impl AcceptedArtifactStore for FixedAcceptedStore {
    fn load_accepted_artifact(
        &self,
        _artifact_digest: WorkflowDigest,
    ) -> Result<AcceptedArtifact, ArtifactEnvelopeError> {
        Ok(self.artifact.clone())
    }
}

fn cap(name: &str, action: u16) -> Capability {
    Capability::new(name.into(), ActionId::new(action))
}

fn contract_with_id(id: u16) -> ActionContract {
    let name: &'static str = match id {
        1000 => "mqa-wave16-1000",
        500 => "mqa-wave16-500",
        _ => "mqa-wave16-default",
    };
    ActionContract {
        id: ActionId::new(id),
        name: ActionName::from_static_infallible(name),
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5_000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::new([]),
    }
}

fn make_ticket(seq: u32) -> ActionTicket {
    ActionTicket {
        run: RunId::new(1),
        step: StepIdx::new(0),
        seq: SeqNo::new(u64::from(seq)),
        action: ActionId::new(1),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: u128::from(seq),
        capacity: 1,
        fencing_token: 0,
    }
}

#[test]
fn mqa01_scenario1_rp018_len_counts_registered_not_sparse_slots() {
    let mut registry = ActionRegistry::new();

    assert_eq!(registry.len(), 0, "empty registry should report len=0");
    assert!(
        registry.is_empty(),
        "empty registry should report is_empty()=true"
    );

    let high_id: u16 = 1000;
    let result = registry.register(contract_with_id(high_id));

    assert_eq!(result, Ok(()), "register(high_id={high_id}) should succeed");

    assert_eq!(
        registry.len(),
        1,
        "len() must equal the registered count (1), not the slot index + 1 ({})",
        usize::from(high_id) + 1
    );
    assert!(
        !registry.is_empty(),
        "is_empty() must be false after a single register"
    );

    let second_id: u16 = 500;
    let register_result = registry.register(contract_with_id(second_id));
    assert!(
        register_result.is_ok(),
        "second register must succeed; got {register_result:?}"
    );
    assert_eq!(
        registry.len(),
        2,
        "len() must reflect two registered actions, not slot capacity"
    );
}

#[test]
fn mqa01_scenario2_rp019_backpressure_threshold_7_is_6_not_5() -> TestResult {
    let new_queue = || {
        BoundedActionCompletionQueue::with_backpressure(7)
            .map_err(|error| format!("capacity 7 is valid: {error:?}"))
    };
    let (queue_with_bp, rx) = new_queue()?;
    check_assert_eq!(queue_with_bp.capacity(), 7);

    let mut warnings: Vec<BackpressureWarning> = Vec::new();
    for i in 0..6u32 {
        let enqueue_result = queue_with_bp.enqueue(make_ticket(i));
        check_condition!(
            enqueue_result.is_ok(),
            "enqueue within capacity; got {enqueue_result:?}"
        );
        while let Ok(w) = rx.try_recv() {
            warnings.push(w);
        }
    }
    check_condition!(
        !warnings.is_empty(),
        "queue at depth 6 of 7 (86%) MUST trigger at least one backpressure warning; \
         threshold(7) is documented as >= 80% (= ceil(5.6) = 6)"
    );
    let first_depth = warnings.first().map(|w| w.depth);
    let first_capacity = warnings.first().map(|w| w.capacity);
    check_assert_eq!(
        first_depth,
        Some(6),
        "first warning should fire when depth crosses threshold(7)=6"
    );
    check_assert_eq!(first_capacity, Some(7));

    let (queue_at_floor, rx_floor) = new_queue()?;
    let mut warnings_floor: Vec<BackpressureWarning> = Vec::new();
    for i in 0..5u32 {
        let enqueue_result = queue_at_floor.enqueue(make_ticket(i));
        check_condition!(
            enqueue_result.is_ok(),
            "enqueue within capacity; got {enqueue_result:?}"
        );
        while let Ok(w) = rx_floor.try_recv() {
            warnings_floor.push(w);
        }
    }
    check_condition!(
        warnings_floor.is_empty(),
        "queue at depth 5 of 7 (71%) MUST NOT trigger a backpressure warning; \
         the documented threshold is >= 80% so 5 < threshold(7)={:?}, got warnings={:?}",
        first_depth,
        warnings_floor
    );

    let (queue_full, rx_full) = new_queue()?;
    let mut warnings_full: Vec<BackpressureWarning> = Vec::new();
    for i in 0..7u32 {
        let enqueue_result = queue_full.enqueue(make_ticket(i));
        check_condition!(
            enqueue_result.is_ok(),
            "enqueue within capacity; got {enqueue_result:?}"
        );
        while let Ok(w) = rx_full.try_recv() {
            warnings_full.push(w);
        }
    }
    check_condition!(
        !warnings_full.is_empty(),
        "queue at depth=7 (full) MUST trigger at least one warning"
    );
    check_assert_eq!(
        warnings_full.first().map(|w| w.depth),
        Some(6),
        "first warning must fire at the threshold-crossing push (depth=6)"
    );
    Ok(())
}

#[test]
fn mqa01_scenario3_ra018_capability_count_mismatch_returns_typed_error()
-> proptest::test_runner::TestCaseResult {
    let required_a = cap("mqa.network.read", 1);
    let required_b = cap("mqa.kv.write", 2);
    let required_c = cap("mqa.fs.append", 3);

    let store = FixedAcceptedStore {
        artifact: accepted_artifact_with_caps(&[
            required_a.clone(),
            required_b.clone(),
            required_c.clone(),
        ])
        .map_err(proptest::test_runner::TestCaseError::fail)?,
    };

    let granted_two =
        CapabilitySet::from_grants(Box::new([required_a.clone(), required_b.clone()]));
    let result_under = admit_artifact_run_with_certificate_floor(
        &store,
        RuntimePolicy::Strict,
        RunId::new(1),
        store.artifact.digest,
        granted_two,
        EventSeq::new(0),
    );
    match result_under {
        Err(AdmissionError::CapabilityDenied { .. }) => {}
        Err(AdmissionError::CapabilityCountMismatch {
            required_count: 3,
            granted_count: 2,
        }) => {}
        other => {
            proptest::prop_assert!(
                matches!(
                    other,
                    Err(AdmissionError::CapabilityDenied { .. })
                        | Err(AdmissionError::CapabilityCountMismatch {
                            required_count: 3,
                            granted_count: 2,
                        })
                ),
                "under-grant (caps=2, required=3) must return CapabilityDenied or \
                 CapabilityCountMismatch {{ required_count: 3, granted_count: 2 }}, got {other:?}"
            );
        }
    }

    let extra = cap("mqa.diagnostics.read", 99);
    let granted_four = CapabilitySet::from_grants(Box::new([
        required_a.clone(),
        required_b.clone(),
        required_c.clone(),
        extra,
    ]));
    let result_over = admit_artifact_run_with_certificate_floor(
        &store,
        RuntimePolicy::Strict,
        RunId::new(2),
        store.artifact.digest,
        granted_four,
        EventSeq::new(0),
    );
    match result_over {
        Err(AdmissionError::CapabilityCountMismatch {
            required_count,
            granted_count,
        }) => {
            proptest::prop_assert_eq!(
                required_count,
                3,
                "required_count must be exactly 3 (artifact declares 3 required capabilities)"
            );
            proptest::prop_assert_eq!(
                granted_count,
                4,
                "granted_count must be exactly 4 (caller supplied 4 capabilities)"
            );
        }
        other => {
            proptest::prop_assert!(
                matches!(
                    other,
                    Err(AdmissionError::CapabilityCountMismatch {
                        required_count: 3,
                        granted_count: 4,
                    })
                ),
                "over-grant (caps=4 superset-of required=3) must return \
                 AdmissionError::CapabilityCountMismatch {{ required_count: 3, granted_count: 4 }}, got {other:?}"
            );
        }
    }

    let req_a = cap("mqa.role.alpha", 10);
    let req_b = cap("mqa.role.beta", 11);
    let store_small_req = FixedAcceptedStore {
        artifact: accepted_artifact_with_caps(&[req_a.clone(), req_b.clone()])
            .map_err(proptest::test_runner::TestCaseError::fail)?,
    };
    let extra_c = cap("mqa.role.gamma", 12);
    let granted_three =
        CapabilitySet::from_grants(Box::new([req_a.clone(), req_b.clone(), extra_c]));
    let result_card = admit_artifact_run_with_certificate_floor(
        &store_small_req,
        RuntimePolicy::Strict,
        RunId::new(3),
        store_small_req.artifact.digest,
        granted_three,
        EventSeq::new(0),
    );
    match result_card {
        Err(AdmissionError::CapabilityCountMismatch {
            required_count: 2,
            granted_count: 3,
        }) => {}
        other => {
            proptest::prop_assert!(
                matches!(
                    other,
                    Err(AdmissionError::CapabilityCountMismatch {
                        required_count: 2,
                        granted_count: 3,
                    })
                ),
                "cardinality mismatch (caps=3 superset-of required=2) must return \
                 AdmissionError::CapabilityCountMismatch {{ required_count: 2, granted_count: 3 }}, got {other:?}"
            );
        }
    }
    Ok(())
}
