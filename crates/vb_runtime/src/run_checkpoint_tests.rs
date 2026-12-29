use crate::admission::RunAdmission;
use crate::primitives::collect::CollectStates;
use crate::run_checkpoint::{RunCheckpointV1, RunCheckpointV1Error, decode_checkpoint_payload};
use crate::shard::types::RunState;
use core::num::NonZeroU16;
use vb_core::capability::CapabilitySet;
use vb_core::frame::RunFrame;
use vb_core::ids::{ActionId, RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::policy::RuntimePolicy;
use vb_core::value_store::ValueStore;
use vb_core::workflow::{CompiledNodeKind, ResourceContract, WorkflowParts};
use vb_storage::RunPolicyPin;

fn workflow() -> Option<vb_core::workflow::CompiledWorkflow> {
    let node = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::ZERO,
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(1)),
    );
    let finish = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(1),
        },
        None,
        None,
    );
    vb_core::workflow::CompiledWorkflow::try_from_parts(WorkflowParts {
        name: Box::from("retry-checkpoint"),
        digest: WorkflowDigest::from_bytes([3; 32]),
        semantic_source_identity: None,
        source_metadata: None,
        nodes: Box::from([node, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([]),
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([vb_core::CompiledInputSlot {
            slot: vb_core::SlotIdx::new(0),
            kind: vb_core::InputSlotKind::Any,
            constraint: vb_core::CompiledInputConstraint::required(),
        }]),
    })
    .ok()
}

fn failed_state(workflow: vb_core::workflow::CompiledWorkflow, run_id: RunId) -> Option<RunState> {
    let mut frame = RunFrame::new(
        run_id,
        StepIdx::ZERO,
        workflow.node_count(),
        workflow.slot_count(),
    )
    .ok()?;
    frame
        .write_slot(SlotIdx::ZERO, vb_core::SlotValue::I64(7))
        .ok()?;
    frame.mark_running(StepIdx::ZERO).ok()?;
    frame.mark_failed(StepIdx::ZERO).ok()?;
    let store = ValueStore::with_max_slots(workflow.resource_contract().max_slots);
    Some(RunState {
        registered_execution: crate::shard::types::RegisteredExecutionMode::Live,
        frame,
        run_attempt: NonZeroU16::MIN,
        workflow,
        store,
        action_attempts: Box::from([0, 0]),
        admission: Some(RunAdmission::new(
            WorkflowDigest::from_bytes([7; 32]),
            run_id,
            CapabilitySet::empty(),
            RuntimePolicy::Strict,
        )),
        run_started_millis: None,
        collect_states: CollectStates::new(),
        journal_bytes_written: 0,
        action_contracts: Box::new([]),
    })
}

#[test]
fn capture_resets_only_retry_step_and_preserves_action_attempts()
-> proptest::test_runner::TestCaseResult {
    let workflow = workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("workflow compilation failed"))?;
    let run_id = RunId::new(41);
    let mut state = failed_state(workflow, run_id)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("failed state setup failed"))?;
    state.journal_bytes_written = 1234;
    state.action_attempts = Box::from([5, 0]);
    let checkpoint = RunCheckpointV1::capture(
        run_id,
        WorkflowDigest::from_bytes([7; 32]),
        NonZeroU16::new(2)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("invalid attempt"))?,
        StepIdx::ZERO,
        9,
        &state,
    )
    .map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("capture failed: {error}"))
    })?;

    proptest::prop_assert_eq!(checkpoint.journal_bytes_written, 1234);
    proptest::prop_assert_eq!(
        &checkpoint.frame.states,
        &[vb_core::frame::CheckpointStepState::Pending; 2]
    );
    proptest::prop_assert_eq!(checkpoint.frame.pc, StepIdx::ZERO);
    proptest::prop_assert_eq!(checkpoint.action_attempts.as_ref(), [5, 0]);
    proptest::prop_assert_eq!(
        state.frame.step_state(StepIdx::ZERO),
        Ok(vb_core::frame::StepState::Failed)
    );
    proptest::prop_assert_eq!(checkpoint.prior_seq, 9);
    let bytes = postcard::to_allocvec(&checkpoint).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("checkpoint encode failed: {error}"))
    })?;
    let decoded: RunCheckpointV1 = postcard::from_bytes(&bytes).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("checkpoint decode failed: {error}"))
    })?;
    proptest::prop_assert_eq!(&decoded, &checkpoint);
    let (restored, attempt, retry_step, prior_seq) = decoded
        .restore(
            state.workflow.clone(),
            WorkflowDigest::from_bytes([7; 32]),
            &state.action_contracts,
        )
        .map_err(|error| {
            proptest::test_runner::TestCaseError::fail(format!(
                "checkpoint restore failed: {error}"
            ))
        })?;
    proptest::prop_assert_eq!(attempt.get(), 2);
    proptest::prop_assert_eq!(retry_step, StepIdx::ZERO);
    proptest::prop_assert_eq!(prior_seq, 9);
    proptest::prop_assert_eq!(
        restored.frame.step_state(StepIdx::ZERO),
        Ok(vb_core::frame::StepState::Pending)
    );
    proptest::prop_assert_eq!(restored.action_attempts.as_ref(), [0, 0]);
    proptest::prop_assert_eq!(restored.journal_bytes_written, 1234);
    Ok(())
}

#[test]
fn restore_rejects_a_checkpoint_for_a_different_workflow() -> proptest::test_runner::TestCaseResult
{
    let workflow = workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("workflow compilation failed"))?;
    let run_id = RunId::new(42);
    let state = failed_state(workflow.clone(), run_id)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("failed state setup failed"))?;
    let mut checkpoint = RunCheckpointV1::capture(
        run_id,
        WorkflowDigest::from_bytes([7; 32]),
        NonZeroU16::new(2)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("invalid attempt"))?,
        StepIdx::ZERO,
        3,
        &state,
    )
    .map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("capture failed: {error}"))
    })?;
    checkpoint.workflow_digest = WorkflowDigest::from_bytes([9; 32]);
    proptest::prop_assert_eq!(
        checkpoint.validate_against(
            &workflow,
            WorkflowDigest::from_bytes([7; 32]),
            &state.action_contracts,
        ),
        Err(RunCheckpointV1Error::WorkflowIdentityMismatch)
    );
    Ok(())
}

#[test]
fn versioned_decoder_rejects_version_1_header_before_layout_decode() -> Result<(), String> {
    let payload = [1, 0, 0, 0];
    let result = decode_checkpoint_payload(&payload);
    match result {
        Err(RunCheckpointV1Error::UnsupportedVersion) => Ok(()),
        Err(other) => Err(format!("expected UnsupportedVersion, got {other}")),
        Ok(cp) => Err(format!(
            "expected version rejection, got checkpoint with version {}",
            cp.version
        )),
    }
}

#[test]
fn versioned_decoder_rejects_version_2_header_before_layout_decode() -> Result<(), String> {
    let payload = [2, 0, 0, 0];
    let result = decode_checkpoint_payload(&payload);
    match result {
        Err(RunCheckpointV1Error::UnsupportedVersion) => Ok(()),
        Err(other) => Err(format!("expected UnsupportedVersion, got {other}")),
        Ok(cp) => Err(format!(
            "expected version rejection, got checkpoint with version {}",
            cp.version
        )),
    }
}

#[test]
fn versioned_decoder_rejects_unrecognized_future_version() -> Result<(), String> {
    let payload = [99, 0, 0, 0];
    let result = decode_checkpoint_payload(&payload);
    match result {
        Err(RunCheckpointV1Error::UnsupportedVersion) => Ok(()),
        Err(other) => Err(format!("expected UnsupportedVersion, got {other}")),
        Ok(cp) => Err(format!(
            "expected version rejection, got checkpoint with version {}",
            cp.version
        )),
    }
}

#[test]
fn versioned_decoder_rejects_truncated_valid_checkpoint() -> proptest::test_runner::TestCaseResult {
    let workflow = workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("workflow compilation failed"))?;
    let run_id = RunId::new(200);
    let state = failed_state(workflow, run_id)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("failed state setup failed"))?;
    let checkpoint = RunCheckpointV1::capture(
        run_id,
        WorkflowDigest::from_bytes([7; 32]),
        NonZeroU16::new(2)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("invalid attempt"))?,
        StepIdx::ZERO,
        9,
        &state,
    )
    .map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("capture failed: {error}"))
    })?;

    proptest::prop_assert_eq!(checkpoint.version, 3);

    let bytes = postcard::to_allocvec(&checkpoint).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("checkpoint encode failed: {error}"))
    })?;

    let full_decode = decode_checkpoint_payload(&bytes).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("full decode should succeed: {error}"))
    })?;
    proptest::prop_assert_eq!(full_decode, checkpoint);

    let truncated = bytes.clone();
    let truncated_len = bytes
        .len()
        .checked_sub(1)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("bytes length underflow"))?;
    let mut truncated_bytes = truncated;
    truncated_bytes.truncate(truncated_len);

    let result = decode_checkpoint_payload(&truncated_bytes);
    match result {
        Err(RunCheckpointV1Error::DecodeError) => Ok(()),
        Err(other) => Err(proptest::test_runner::TestCaseError::fail(format!(
            "expected DecodeError for truncated payload, got {other}"
        ))),
        Ok(cp) => Err(proptest::test_runner::TestCaseError::fail(format!(
            "expected failure for truncated payload, got checkpoint with version {}",
            cp.version
        ))),
    }
}

#[test]
fn versioned_decoder_rejects_malformed_payload() -> Result<(), String> {
    let payload = [
        3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0,
    ];
    let result = decode_checkpoint_payload(&payload);
    match result {
        Err(RunCheckpointV1Error::DecodeError) => Ok(()),
        Err(other) => Err(format!("expected DecodeError, got {other}")),
        Ok(cp) => Err(format!(
            "expected decode failure, got checkpoint with version {}",
            cp.version
        )),
    }
}

#[test]
fn versioned_decoder_rejects_empty_payload() -> Result<(), String> {
    let result = decode_checkpoint_payload(&[]);
    match result {
        Err(RunCheckpointV1Error::UnsupportedVersion) => Ok(()),
        Err(other) => Err(format!(
            "expected UnsupportedVersion for empty payload, got {other}"
        )),
        Ok(cp) => Err(format!(
            "expected failure for empty payload, got checkpoint with version {}",
            cp.version
        )),
    }
}

#[test]
fn versioned_decoder_rejects_truncated_varint_version() -> Result<(), String> {
    let payload = [255u8];
    let result = decode_checkpoint_payload(&payload);
    match result {
        Err(RunCheckpointV1Error::UnsupportedVersion) => Ok(()),
        Err(other) => Err(format!(
            "expected UnsupportedVersion for truncated varint, got {other}"
        )),
        Ok(cp) => Err(format!(
            "expected failure for truncated varint, got checkpoint with version {}",
            cp.version
        )),
    }
}

#[test]
fn versioned_checkpoint_roundtrips_version_3_through_decoder()
-> proptest::test_runner::TestCaseResult {
    let workflow = workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("workflow compilation failed"))?;
    let run_id = RunId::new(101);
    let state = failed_state(workflow, run_id)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("failed state setup failed"))?;
    let checkpoint = RunCheckpointV1::capture(
        run_id,
        WorkflowDigest::from_bytes([7; 32]),
        NonZeroU16::new(2)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("invalid attempt"))?,
        StepIdx::ZERO,
        9,
        &state,
    )
    .map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("capture failed: {error}"))
    })?;

    proptest::prop_assert_eq!(checkpoint.version, 3);

    let bytes = postcard::to_allocvec(&checkpoint).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("checkpoint encode failed: {error}"))
    })?;
    let decoded = decode_checkpoint_payload(&bytes).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("version-aware decode failed: {error}"))
    })?;
    proptest::prop_assert_eq!(&decoded, &checkpoint);
    proptest::prop_assert_eq!(decoded.version, 3);
    Ok(())
}

#[test]
fn versioned_checkpoint_roundtrips_run_started_millis_through_decoder()
-> proptest::test_runner::TestCaseResult {
    let workflow = workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("workflow compilation failed"))?;
    let run_id = RunId::new(102);
    let mut state = failed_state(workflow, run_id)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("failed state setup failed"))?;
    state.run_started_millis = Some(1_700_000_000_000);
    let checkpoint = RunCheckpointV1::capture(
        run_id,
        WorkflowDigest::from_bytes([7; 32]),
        NonZeroU16::new(2)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("invalid attempt"))?,
        StepIdx::ZERO,
        9,
        &state,
    )
    .map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("capture failed: {error}"))
    })?;
    proptest::prop_assert_eq!(checkpoint.run_started_millis, Some(1_700_000_000_000));
    let bytes = postcard::to_allocvec(&checkpoint).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("checkpoint encode failed: {error}"))
    })?;
    let decoded = decode_checkpoint_payload(&bytes).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("version-aware decode failed: {error}"))
    })?;
    proptest::prop_assert_eq!(&decoded, &checkpoint);
    proptest::prop_assert_eq!(decoded.run_started_millis, Some(1_700_000_000_000));
    Ok(())
}

#[test]
fn versioned_decoder_rejects_version_2_header() -> Result<(), String> {
    let workflow = workflow().ok_or_else(|| "workflow compilation failed".to_string())?;
    let run_id = RunId::new(103);
    let state =
        failed_state(workflow, run_id).ok_or_else(|| "failed state setup failed".to_string())?;
    let checkpoint = RunCheckpointV1::capture(
        run_id,
        WorkflowDigest::from_bytes([7; 32]),
        NonZeroU16::new(2).ok_or_else(|| "invalid attempt".to_string())?,
        StepIdx::ZERO,
        9,
        &state,
    )
    .map_err(|error| format!("capture failed: {error}"))?;
    let mut bytes = postcard::to_allocvec(&checkpoint)
        .map_err(|error| format!("checkpoint encode failed: {error}"))?;
    bytes[0] = 2;
    match decode_checkpoint_payload(&bytes) {
        Err(RunCheckpointV1Error::UnsupportedVersion) => Ok(()),
        Err(other) => Err(format!("expected UnsupportedVersion, got {other}")),
        Ok(cp) => Err(format!(
            "expected version rejection, got checkpoint with version {}",
            cp.version
        )),
    }
}

#[test]
fn versioned_decoder_preserves_pinned_admission_through_roundtrip()
-> proptest::test_runner::TestCaseResult {
    let workflow = workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("workflow compilation failed"))?;
    let run_id = RunId::new(102);
    let policy_digest = WorkflowDigest::from_bytes([11; 32]);
    let mut admission = RunAdmission::new(
        WorkflowDigest::from_bytes([7; 32]),
        run_id,
        CapabilitySet::empty(),
        RuntimePolicy::Strict,
    );
    admission = admission.with_policy_pin(RunPolicyPin::Pinned(policy_digest));

    let state = failed_state(workflow, run_id)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("failed state setup failed"))?;
    let state_with_pin = RunState {
        admission: Some(admission),
        ..state
    };

    let checkpoint = RunCheckpointV1::capture(
        run_id,
        WorkflowDigest::from_bytes([7; 32]),
        NonZeroU16::new(2)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("invalid attempt"))?,
        StepIdx::ZERO,
        15,
        &state_with_pin,
    )
    .map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("capture failed: {error}"))
    })?;

    let captured_pin = checkpoint.admission.as_ref().map(|a| a.policy_pin());
    proptest::prop_assert_eq!(captured_pin, Some(RunPolicyPin::Pinned(policy_digest)));

    let bytes = postcard::to_allocvec(&checkpoint).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("checkpoint encode failed: {error}"))
    })?;
    let decoded = decode_checkpoint_payload(&bytes).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("version-aware decode failed: {error}"))
    })?;

    let restored_pin = decoded.admission.as_ref().map(|a| a.policy_pin());
    proptest::prop_assert_eq!(
        restored_pin,
        Some(RunPolicyPin::Pinned(policy_digest)),
        "policy pin must be preserved through version-aware decode roundtrip"
    );

    proptest::prop_assert_eq!(
        decoded,
        checkpoint,
        "full checkpoint must roundtrip exactly"
    );
    Ok(())
}

struct BoundCheckpointFixture {
    workflow: vb_core::workflow::CompiledWorkflow,
    state: RunState,
    artifact_digest: WorkflowDigest,
    input_digest: vb_core::ids::WorkflowDigest,
    budget: vb_core::budget::AggregateResourceBudget,
    full_admission: RunAdmission,
    checkpoint: RunCheckpointV1,
}

fn make_bound_checkpoint_fixture() -> Result<BoundCheckpointFixture, String> {
    let workflow = workflow().ok_or_else(|| "workflow compilation failed".to_string())?;
    let run_id = RunId::new(500);
    let mut state = failed_state(workflow.clone(), run_id)
        .ok_or_else(|| "failed state setup failed".to_string())?;

    let artifact_digest = WorkflowDigest::from_bytes([7; 32]);
    let input_digest = vb_core::ids::WorkflowDigest::from_bytes([0x55; 32]);
    let budget = vb_core::budget::AggregateResourceBudget {
        max_steps_executable: 100,
        max_action_tickets: 10,
        max_parallel_in_flight: 1,
        max_retries_per_action: 1,
        max_gather_pages: 1,
        max_gather_items: 1,
        max_for_each_iterations: 1,
        max_together_branches: 1,
        max_repeat_attempts: 1,
        max_run_time_seconds: 60,
        max_result_bytes: 1000,
        max_total_slots_written: 10,
        max_timer_entries: 1,
        max_trace_events: 10,
        max_queue_depth: 10,
        max_journal_batch_bytes: 1024,
        max_ipc_payload_bytes: 1024,
        max_blob_bytes: 1000,
        max_input_bytes: 1000,
        max_step_budget_per_tick: 10,
        max_transitions_per_tick: 10,
        max_open_gates: 1,
        max_signal_subscriptions: 1,
        max_incident_emissions: 1,
        max_transitions: 100,
        max_journal_bytes_total: 10240,
        max_value_store_entries: 10,
        max_cost_units: 100,
    };

    let compat_inputs =
        vb_storage::compat::artifact_ir_version_inputs(vb_storage::compat::CURRENT_IR_VERSION);
    let decision = vb_storage::compat::decide_boundary(
        compat_inputs,
        vb_storage::compat::schema_version_digest(vb_storage::compat::CURRENT_IR_VERSION),
        vb_storage::compat::schema_version_digest(vb_storage::compat::CURRENT_IR_VERSION),
    );

    let full_admission = RunAdmission::new(
        artifact_digest,
        run_id,
        state.admission.clone().map_or_else(
            || vb_core::capability::CapabilitySet::empty(),
            |a| a.granted_capabilities().clone(),
        ),
        vb_core::policy::RuntimePolicy::Strict,
    )
    .with_input_digest(vb_storage::RunInputBinding::Digest(input_digest))
    .with_attached_budget(budget)
    .with_tenant(vb_core::ids::TenantId::new(42))
    .with_policy_pin(vb_storage::RunPolicyPin::Pinned(artifact_digest))
    .with_ir_compat_decision(decision);

    state.admission = Some(full_admission.clone());

    let checkpoint = RunCheckpointV1::capture(
        run_id,
        artifact_digest,
        NonZeroU16::new(1).ok_or_else(|| "invalid attempt".to_string())?,
        StepIdx::ZERO,
        0,
        &state,
    )
    .map_err(|e| format!("capture failed: {e}"))?;

    Ok(BoundCheckpointFixture {
        workflow,
        state,
        artifact_digest,
        input_digest,
        budget,
        full_admission,
        checkpoint,
    })
}

#[test]
fn nested_checkpoint_preserves_full_bound_admission() -> proptest::test_runner::TestCaseResult {
    let fixture =
        make_bound_checkpoint_fixture().map_err(proptest::test_runner::TestCaseError::fail)?;
    let BoundCheckpointFixture {
        workflow,
        state,
        artifact_digest,
        input_digest,
        budget,
        full_admission,
        checkpoint,
    } = fixture;

    proptest::prop_assert_eq!(checkpoint.version, 3, "checkpoint version should be 3");
    proptest::prop_assert_eq!(
        checkpoint.admission.as_ref().map(|a| a.input_digest()),
        Some(vb_storage::RunInputBinding::Digest(input_digest)),
        "checkpoint should have bound input digest"
    );
    proptest::prop_assert_eq!(
        checkpoint.admission.as_ref().and_then(|a| a.budget()),
        Some(budget),
        "checkpoint should have budget"
    );
    proptest::prop_assert_eq!(
        checkpoint.admission.as_ref().map(|a| a.tenant()),
        Some(Some(vb_core::ids::TenantId::new(42))),
        "checkpoint should have tenant"
    );

    let bytes = postcard::to_allocvec(&checkpoint).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("checkpoint encode failed: {e}"))
    })?;
    let decoded: RunCheckpointV1 = postcard::from_bytes(&bytes).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("checkpoint decode failed: {e}"))
    })?;

    proptest::prop_assert_eq!(
        &decoded,
        &checkpoint,
        "decoded checkpoint should match original"
    );

    let (restored, _, _, _) = decoded
        .restore(workflow.clone(), artifact_digest, &state.action_contracts)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("restore failed: {e}")))?;

    proptest::prop_assert_eq!(
        restored.admission,
        Some(full_admission),
        "restored admission should be complete and identical to original"
    );

    Ok(())
}

#[test]
fn decode_rejects_valid_checkpoint_with_one_byte_suffix() -> proptest::test_runner::TestCaseResult {
    let fixture =
        make_bound_checkpoint_fixture().map_err(proptest::test_runner::TestCaseError::fail)?;
    let BoundCheckpointFixture {
        checkpoint,
        full_admission,
        ..
    } = fixture;

    let bytes = postcard::to_allocvec(&checkpoint).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("checkpoint encode failed: {error}"))
    })?;

    let baseline = decode_checkpoint_payload(&bytes).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("baseline decode failed: {error}"))
    })?;
    proptest::prop_assert_eq!(&baseline, &checkpoint);
    proptest::prop_assert_eq!(baseline.admission, Some(full_admission.clone()));

    let mut with_suffix = bytes.clone();
    with_suffix.push(0xFF);

    let result = decode_checkpoint_payload(&with_suffix);
    match result {
        Err(RunCheckpointV1Error::DecodeError) => Ok(()),
        Err(other) => Err(proptest::test_runner::TestCaseError::fail(format!(
            "expected DecodeError for one-byte suffix, got {other}"
        ))),
        Ok(cp) => Err(proptest::test_runner::TestCaseError::fail(format!(
            "expected decode failure for one-byte suffix, got checkpoint with version {}",
            cp.version
        ))),
    }
}

#[test]
fn decode_rejects_valid_checkpoint_with_multi_byte_suffix() -> proptest::test_runner::TestCaseResult
{
    let fixture =
        make_bound_checkpoint_fixture().map_err(proptest::test_runner::TestCaseError::fail)?;
    let BoundCheckpointFixture { checkpoint, .. } = fixture;

    let bytes = postcard::to_allocvec(&checkpoint).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("checkpoint encode failed: {error}"))
    })?;

    let baseline = decode_checkpoint_payload(&bytes).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("baseline decode failed: {error}"))
    })?;
    proptest::prop_assert_eq!(baseline, checkpoint);

    let mut with_suffix = bytes.clone();
    with_suffix.push(0x00);
    with_suffix.push(0x00);
    with_suffix.push(0x00);

    let result = decode_checkpoint_payload(&with_suffix);
    match result {
        Err(RunCheckpointV1Error::DecodeError) => Ok(()),
        Err(other) => Err(proptest::test_runner::TestCaseError::fail(format!(
            "expected DecodeError for multi-byte suffix, got {other}"
        ))),
        Ok(cp) => Err(proptest::test_runner::TestCaseError::fail(format!(
            "expected decode failure for multi-byte suffix, got checkpoint with version {}",
            cp.version
        ))),
    }
}

#[test]
fn decode_rejects_valid_checkpoint_truncated_by_one_byte() -> proptest::test_runner::TestCaseResult
{
    let fixture =
        make_bound_checkpoint_fixture().map_err(proptest::test_runner::TestCaseError::fail)?;
    let BoundCheckpointFixture { checkpoint, .. } = fixture;

    let bytes = postcard::to_allocvec(&checkpoint).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("checkpoint encode failed: {error}"))
    })?;

    let baseline = decode_checkpoint_payload(&bytes).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("baseline decode failed: {error}"))
    })?;
    proptest::prop_assert_eq!(baseline, checkpoint);

    let truncated_len = bytes
        .len()
        .checked_sub(1)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("bytes length underflow"))?;
    let truncated = bytes
        .get(..truncated_len)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("truncated slice failed"))?;

    let result = decode_checkpoint_payload(truncated);
    match result {
        Err(RunCheckpointV1Error::DecodeError) => Ok(()),
        Err(other) => Err(proptest::test_runner::TestCaseError::fail(format!(
            "expected DecodeError for truncated checkpoint, got {other}"
        ))),
        Ok(cp) => Err(proptest::test_runner::TestCaseError::fail(format!(
            "expected decode failure for truncated checkpoint, got checkpoint with version {}",
            cp.version
        ))),
    }
}

#[test]
fn retry_authority_checks_position_before_attempt_count_and_admission()
-> proptest::test_runner::TestCaseResult {
    use RunCheckpointV1Error::{
        ActionAttemptCountMismatch, MissingAdmissionAuthority, RetryStepMismatch,
    };
    use proptest::{prop_assert_eq, test_runner::TestCaseError};

    let run = RunId::new(41);
    let digest = WorkflowDigest::from_bytes([7; 32]);
    let state = workflow()
        .and_then(|plan| failed_state(plan, run))
        .ok_or_else(|| TestCaseError::fail("failed state setup failed"))?;
    let mut image =
        RunCheckpointV1::capture(run, digest, NonZeroU16::MIN, StepIdx::ZERO, 9, &state)
            .map_err(|error| TestCaseError::fail(format!("capture failed: {error:?}")))?;
    let validate = |image: &RunCheckpointV1| image.validate_against(&state.workflow, digest, &[]);
    prop_assert_eq!(validate(&image), Ok(()));
    image.admission = None;
    prop_assert_eq!(validate(&image), Err(MissingAdmissionAuthority));
    image.action_attempts = Box::from([]);
    prop_assert_eq!(validate(&image), Err(ActionAttemptCountMismatch));
    image.frame.pc = StepIdx::new(1);
    prop_assert_eq!(validate(&image), Err(RetryStepMismatch));
    image.retry_step = StepIdx::new(2);
    image.frame.pc = image.retry_step;
    prop_assert_eq!(validate(&image), Err(RetryStepMismatch));
    Ok(())
}

#[test]
fn checkpoint_identity_rejects_wrapped_dimensions_and_reports_first_mismatch()
-> proptest::test_runner::TestCaseResult {
    use RunCheckpointV1Error as Error;
    use proptest::{prop_assert_eq, test_runner::TestCaseError};

    let fixture = make_bound_checkpoint_fixture().map_err(TestCaseError::fail)?;
    let validate = |image: &RunCheckpointV1| {
        image.validate_against(&fixture.workflow, fixture.artifact_digest, &[])
    };
    let mut image = fixture.checkpoint;
    prop_assert_eq!(validate(&image), Ok(()));
    image.frame.slots.resize(65_538, None);
    prop_assert_eq!(validate(&image), Err(Error::FrameDimensionsMismatch));
    image.frame.slots.truncate(2);
    image.frame.states.clear();
    prop_assert_eq!(validate(&image), Err(Error::FrameDimensionsMismatch));
    image.frame.run_id = RunId::new(999);
    prop_assert_eq!(validate(&image), Err(Error::RunIdentityMismatch));
    image.artifact_digest = WorkflowDigest::from_bytes([0; 32]);
    prop_assert_eq!(validate(&image), Err(Error::ArtifactIdentityMismatch));
    image.workflow_digest = WorkflowDigest::from_bytes([0; 32]);
    prop_assert_eq!(validate(&image), Err(Error::WorkflowIdentityMismatch));
    image.version = 2;
    prop_assert_eq!(validate(&image), Err(Error::UnsupportedVersion));
    Ok(())
}

#[test]
fn checkpoint_rejects_foreign_admission_before_artifact_mismatch()
-> proptest::test_runner::TestCaseResult {
    use RunCheckpointV1Error::{AdmissionRunMismatch, ArtifactIdentityMismatch};
    use proptest::{prop_assert_eq, test_runner::TestCaseError};

    let fixture = make_bound_checkpoint_fixture().map_err(TestCaseError::fail)?;
    let mut image = fixture.checkpoint;
    let wrong = WorkflowDigest::from_bytes([0x42; 32]);
    let foreign = RunId::new(u64::MAX);
    for (run, digest, error) in [
        (foreign, fixture.artifact_digest, AdmissionRunMismatch),
        (foreign, wrong, AdmissionRunMismatch),
        (image.run_id, wrong, ArtifactIdentityMismatch),
    ] {
        image.admission = Some(RunAdmission::new(
            digest,
            run,
            CapabilitySet::empty(),
            RuntimePolicy::Strict,
        ));
        let result = image.validate_against(&fixture.workflow, fixture.artifact_digest, &[]);
        prop_assert_eq!(result, Err(error));
    }
    Ok(())
}

pub(crate) fn timer_image() -> Result<(vb_core::CompiledWorkflow, RunCheckpointV1), String> {
    let mut parts = workflow().ok_or("plan")?.to_parts();
    parts.nodes.first_mut().ok_or("no action")?.retry =
        Some(vb_core::workflow::CompiledRetryPolicy {
            max_attempts: 3,
            delay_ms: 25,
        });
    let plan = vb_core::CompiledWorkflow::try_from_parts(parts).map_err(|e| e.to_string())?;
    let run = RunId::new(41);
    let mut state = failed_state(plan.clone(), run).ok_or("state")?;
    state.action_attempts = Box::from([2, 0]);
    let image = RunCheckpointV1::capture(
        run,
        WorkflowDigest::from_bytes([7; 32]),
        NonZeroU16::MIN,
        StepIdx::ZERO,
        8,
        &state,
    )
    .map_err(|e| e.to_string())?;
    Ok((plan, image))
}
