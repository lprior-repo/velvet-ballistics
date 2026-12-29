#![forbid(unsafe_code)]

use std::path::Path;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use vb_core::action::{
    ActionContract, ActionFailure, ActionFailureCode, ActionName, ActionOutputReady, ActionTicket,
    Idempotency, RetrySafety, SideEffect,
};
use vb_core::capability::{Capability, CapabilitySet};
use vb_core::ids::{ActionId, ConstIdx, ListId, RunId, SeqNo, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::manual_gate::{
    ApproverId, ApproverRole, BoundManualGate, GateBinding, GateDecision, GateDecisionInput,
    GateDigest, GateId, GateOutcome, ManualGate, RiskClass, SeparationOfDuties,
};
use vb_core::policy::RuntimePolicy;
use vb_core::value::{ConstValue, SlotValue, Taint};
use vb_core::workflow::{
    CompiledInputConstraint, CompiledInputSlot, CompiledNode, CompiledNodeKind, CompiledWorkflow,
    InputSlotKind, ResourceContract, WorkflowParts,
};
use vb_runtime::RuntimeError;
use vb_runtime::engine::compute_idempotency_key;
use vb_runtime::journal::StorageRuntimeJournal;
use vb_runtime::recovery::{RecoveredRunBoundaryKind, RuntimeRecoveryProduct};
use vb_runtime::runtime::Runtime;
use vb_storage::admission::submit_artifact_with_contracts;
use vb_storage::{EventSeq, FjallConfig, FjallJournal, JournalEvent, encode_slot_written_extra};

#[path = "common/mod.rs"]
mod common;

use common::runtime_fixture::{shard_count, strict_config};
use common::workflow_fixture::node;

fn action_then_finish_workflow() -> Result<CompiledWorkflow, String> {
    workflow_from_parts(
        "fjall_pending_action_recovery",
        Box::from([
            node(
                0,
                Some(1),
                Some(1),
                CompiledNodeKind::Do {
                    action: ActionId::new(0),
                    input: SlotIdx::ZERO,
                },
            ),
            node(
                1,
                None,
                None,
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(1),
                },
            ),
        ]),
        Box::from([]),
        2,
        Box::new([common::workflow_fixture::required_input(
            0,
            vb_core::workflow::InputSlotKind::Any,
        )]),
    )
}

fn wait_then_finish_workflow() -> Result<CompiledWorkflow, String> {
    workflow_from_parts(
        "fjall_wait_timer_recovery",
        Box::from([
            node(
                0,
                None,
                Some(1),
                CompiledNodeKind::WaitUntil {
                    deadline_slot: SlotIdx::ZERO,
                },
            ),
            node(
                1,
                None,
                None,
                CompiledNodeKind::Finish {
                    result: SlotIdx::ZERO,
                },
            ),
        ]),
        Box::from([]),
        1,
        Box::new([common::workflow_fixture::required_input(
            0,
            vb_core::workflow::InputSlotKind::I64,
        )]),
    )
}

fn ask_then_finish_workflow() -> Result<CompiledWorkflow, String> {
    workflow_from_parts(
        "fjall_ask_timer_recovery",
        Box::from([
            node(
                0,
                Some(1),
                Some(1),
                CompiledNodeKind::Ask {
                    prompt: SlotIdx::ZERO,
                    timeout_slot: None.into(),
                },
            ),
            node(
                1,
                None,
                Some(2),
                CompiledNodeKind::AskResume {
                    answer: SlotIdx::new(1),
                },
            ),
            node(
                2,
                None,
                None,
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(1),
                },
            ),
        ]),
        Box::from([]),
        2,
        Box::new([common::workflow_fixture::required_input(
            0,
            vb_core::workflow::InputSlotKind::Any,
        )]),
    )
}

fn timed_ask_then_finish_workflow() -> Result<CompiledWorkflow, String> {
    workflow_from_parts(
        "fjall_timed_ask_recovery",
        Box::from([
            node(
                0,
                Some(2),
                Some(1),
                CompiledNodeKind::Ask {
                    prompt: SlotIdx::ZERO,
                    timeout_slot: Some(SlotIdx::new(1)).into(),
                },
            ),
            node(
                1,
                None,
                Some(2),
                CompiledNodeKind::AskResume {
                    answer: SlotIdx::new(2),
                },
            ),
            node(
                2,
                None,
                None,
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(2),
                },
            ),
        ]),
        Box::from([]),
        3,
        Box::new([
            common::workflow_fixture::required_input(0, vb_core::workflow::InputSlotKind::Any),
            common::workflow_fixture::required_input(1, vb_core::workflow::InputSlotKind::I64),
        ]),
    )
}

fn workflow_from_parts(
    name: &str,
    nodes: Box<[CompiledNode]>,
    constants: Box<[ConstValue]>,
    slot_count: u16,
    input_slots: Box<[vb_core::workflow::CompiledInputSlot]>,
) -> Result<CompiledWorkflow, String> {
    workflow_from_parts_with_inputs(name, input_slots, nodes, constants, slot_count)
}

fn workflow_from_parts_with_inputs(
    name: &str,
    input_slots: Box<[CompiledInputSlot]>,
    nodes: Box<[CompiledNode]>,
    constants: Box<[ConstValue]>,
    slot_count: u16,
) -> Result<CompiledWorkflow, String> {
    let mut parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots,
        name: Box::from(name),
        digest: WorkflowDigest::from_bytes([0; 32]),
        nodes,
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants,
        slot_count,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
    };
    let hash_bytes = postcard::to_allocvec(&parts).map_err(|err| err.to_string())?;
    parts.digest = WorkflowDigest::from_bytes(blake3::hash(&hash_bytes).into());
    CompiledWorkflow::try_from_parts(parts).map_err(|err| err.to_string())
}

fn required_capability(action: ActionId) -> Capability {
    Capability::new(Box::from("fjall.pending_action.recovery"), action)
}

fn action_contract(action: ActionId) -> Result<ActionContract, String> {
    Ok(ActionContract {
        id: action,
        name: ActionName::new("fjall-recovery-action").map_err(|err| err.to_string())?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::from([required_capability(action)]),
    })
}

fn divergent_action_contract(action: ActionId) -> Result<ActionContract, String> {
    let mut contract = action_contract(action)?;
    contract.max_output_bytes = contract
        .max_output_bytes
        .checked_add(1)
        .ok_or_else(|| String::from("action contract max_output_bytes overflow"))?;
    Ok(contract)
}

fn action_contract_abi_digest(contract: &ActionContract) -> Result<WorkflowDigest, String> {
    let bytes = postcard::to_allocvec(contract).map_err(|err| err.to_string())?;
    Ok(WorkflowDigest::from_bytes(blake3::hash(&bytes).into()))
}

fn accepted_artifact_action_abi_digest(
    artifact: &vb_storage::admission::AcceptedArtifact,
    action: ActionId,
) -> Result<WorkflowDigest, String> {
    let contract = artifact
        .action_contracts
        .iter()
        .find(|contract| contract.id == action)
        .ok_or_else(|| format!("accepted artifact missing contract for action {action:?}"))?;
    action_contract_abi_digest(contract)
}

fn zero_digest() -> WorkflowDigest {
    WorkflowDigest::from_bytes([0u8; 32])
}

fn action_grants(action: ActionId) -> CapabilitySet {
    CapabilitySet::from_grants(Box::from([required_capability(action)]))
}

fn open_journal(path: &Path) -> Result<Arc<FjallJournal>, String> {
    FjallJournal::open(path, Some(FjallConfig::default()))
        .map(Arc::new)
        .map_err(|err| err.to_string())
}

fn pending_ticket(run: RunId, action: ActionId) -> ActionTicket {
    ActionTicket {
        run,
        step: StepIdx::ZERO,
        seq: SeqNo::ZERO,
        action,
        run_attempt: 1,
        attempt: 1,
        idempotency_key: compute_idempotency_key(run, 1, SeqNo::ZERO, action),
        capacity: 1,
        fencing_token: 0,
    }
}

fn ready_output(slot: SlotIdx, value: SlotValue) -> Result<ActionOutputReady, String> {
    let encoded = encoded_slot_value(value)?;
    let encoded_len = u32::try_from(encoded.len()).map_err(|err| err.to_string())?;
    Ok(ActionOutputReady {
        output_slot: slot,
        value,
        taint: Taint::Clean,
        encoded_len,
    })
}

fn encoded_slot_value(value: SlotValue) -> Result<Vec<u8>, String> {
    postcard::to_allocvec(&value).map_err(|err| err.to_string())
}

struct AdmissionFixture {
    run: RunId,
    workflow_digest: WorkflowDigest,
    artifact_digest: WorkflowDigest,
    granted_capabilities: CapabilitySet,
    policy: RuntimePolicy,
}

fn current_admission_prefix(
    admission: AdmissionFixture,
    workflow: &CompiledWorkflow,
    artifact: &vb_storage::AcceptedArtifact,
    input_digest: WorkflowDigest,
) -> Result<[JournalEvent; 4], String> {
    let AdmissionFixture {
        run,
        workflow_digest,
        artifact_digest,
        granted_capabilities,
        policy,
    } = admission;
    let budget = vb_core::AggregateResourceBudget::from_workflow(workflow)
        .map_err(|err| format!("compute current workflow budget: {err:?}"))?;
    let started_millis = u64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|err| err.to_string())?
            .as_millis(),
    )
    .map_err(|err| err.to_string())?;
    Ok([
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: workflow_digest,
        },
        JournalEvent::RunAdmissionBudget {
            run,
            seq: EventSeq::new(1),
            artifact_digest,
            input_digest: vb_storage::RunInputBinding::Digest(input_digest),
            policy_pin: vb_storage::RunPolicyPin::Pinned(artifact.policy_digest),
            granted_capabilities,
            policy,
            budget,
        },
        JournalEvent::CompatibilityDecisionEvent {
            run,
            seq: EventSeq::new(2),
            decision: vb_storage::compat::decide_boundary(
                vb_storage::compat::artifact_ir_version_inputs(artifact.artifact_version),
                vb_storage::compat::schema_version_digest(artifact.artifact_version),
                vb_storage::compat::schema_version_digest(vb_storage::compat::CURRENT_IR_VERSION),
            ),
        },
        JournalEvent::RunBudgetOriginEvent {
            run,
            seq: EventSeq::new(3),
            started_millis,
        },
    ])
}

fn append_current_admission(
    journal: &FjallJournal,
    run: RunId,
    workflow: &CompiledWorkflow,
    artifact: &vb_storage::AcceptedArtifact,
    granted_capabilities: CapabilitySet,
    policy: RuntimePolicy,
    inputs: Box<[(SlotIdx, SlotValue)]>,
) -> Result<(), String> {
    let record = vb_storage::RunInputsRecord::new(
        run,
        artifact.digest,
        artifact.source_digest,
        workflow,
        inputs,
    )
    .map_err(|err| format!("construct retained inputs: {err:?}"))?;
    let events = current_admission_prefix(
        AdmissionFixture {
            run,
            workflow_digest: workflow.digest(),
            artifact_digest: artifact.digest,
            granted_capabilities,
            policy,
        },
        workflow,
        artifact,
        record.input_digest(),
    )?;
    journal
        .append_runtime_admission_batch(&events, &record, vb_storage::DurabilityProfile::Strict)
        .map_err(|err| format!("append retained current admission: {err:?}"))
}

fn write_pending_action_events(
    journal: &FjallJournal,
    run: RunId,
    workflow: &CompiledWorkflow,
    artifact: &vb_storage::AcceptedArtifact,
    ticket: ActionTicket,
    action_abi_digest: WorkflowDigest,
) -> Result<(), String> {
    write_pending_action_events_custom(
        journal,
        AdmissionFixture {
            run,
            workflow_digest: workflow.digest(),
            artifact_digest: artifact.digest,
            granted_capabilities: action_grants(ticket.action),
            policy: RuntimePolicy::Strict,
        },
        workflow,
        artifact,
        ticket,
        action_abi_digest,
    )
}

fn write_pending_action_events_custom(
    journal: &FjallJournal,
    admission: AdmissionFixture,
    workflow: &CompiledWorkflow,
    artifact: &vb_storage::AcceptedArtifact,
    ticket: ActionTicket,
    action_abi_digest: WorkflowDigest,
) -> Result<(), String> {
    write_pending_action_events_with_input(
        journal,
        admission,
        workflow,
        artifact,
        ticket,
        action_abi_digest,
        SlotValue::I64(0),
    )
}

fn write_pending_action_events_with_input(
    journal: &FjallJournal,
    admission: AdmissionFixture,
    workflow: &CompiledWorkflow,
    artifact: &vb_storage::AcceptedArtifact,
    ticket: ActionTicket,
    action_abi_digest: WorkflowDigest,
    input_value: SlotValue,
) -> Result<(), String> {
    let run = admission.run;
    if admission.workflow_digest == workflow.digest()
        && admission.artifact_digest == artifact.digest
    {
        let retained_value = match &input_value {
            SlotValue::List(_) | SlotValue::Object(_) | SlotValue::Blob(_) => SlotValue::I64(0),
            value => *value,
        };
        append_current_admission(
            journal,
            run,
            workflow,
            artifact,
            admission.granted_capabilities,
            admission.policy,
            Box::from([(SlotIdx::ZERO, retained_value)]),
        )?;
    } else {
        let input_digest =
            vb_storage::inputs::compute_input_digest(&[(SlotIdx::ZERO, input_value)])
                .map_err(|err| format!("compute malformed-fixture input digest: {err:?}"))?;
        let events = current_admission_prefix(admission, workflow, artifact, input_digest)?;
        append_events(journal, events)?;
    }
    let events = pending_action_rows(run, ticket, action_abi_digest, input_value)?;
    for event in events {
        journal
            .append_strict(&event)
            .map_err(|err| format!("append {:?}: {err:?}", event.record_kind()))?;
    }
    Ok(())
}

fn pending_action_rows(
    run: RunId,
    ticket: ActionTicket,
    action_abi_digest: WorkflowDigest,
    input_value: SlotValue,
) -> Result<[JournalEvent; 3], String> {
    let input_bytes = encoded_slot_value(input_value)?;
    let input_extra =
        encode_slot_written_extra(Taint::Clean, None).map_err(|err| format!("{err:?}"))?;
    Ok([
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(4),
            slot: SlotIdx::ZERO,
            value: Some(input_bytes),
            extra: Some(input_extra),
            attempt: 1,
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(5),
            step: StepIdx::ZERO,
            attempt: 1,
        },
        JournalEvent::ActionScheduledTicket {
            run,
            seq: EventSeq::new(6),
            ticket,
            input: SlotIdx::ZERO,
            output: SlotIdx::new(1),
            action_abi_digest,
        },
    ])
}

fn stored_action_schedule(
    events: &[JournalEvent],
    action: ActionId,
) -> Result<(ActionTicket, WorkflowDigest), String> {
    for event in events {
        if let JournalEvent::ActionScheduledTicket {
            ticket,
            action_abi_digest,
            ..
        } = event
            && ticket.action == action
        {
            return Ok((*ticket, *action_abi_digest));
        }
    }
    Err(format!(
        "expected stored ActionScheduledTicket for action {action:?}"
    ))
}

fn has_stored_action_schedule(events: &[JournalEvent]) -> bool {
    events
        .iter()
        .any(|event| matches!(event, JournalEvent::ActionScheduledTicket { .. }))
}

fn write_wait_boundary_events(
    journal: &FjallJournal,
    run: RunId,
    workflow: &CompiledWorkflow,
    artifact: &vb_storage::AcceptedArtifact,
) -> Result<(), String> {
    let deadline_bytes = encoded_slot_value(SlotValue::I64(0))?;
    let deadline_extra =
        encode_slot_written_extra(Taint::Clean, None).map_err(|err| format!("{err:?}"))?;
    append_current_admission(
        journal,
        run,
        workflow,
        artifact,
        CapabilitySet::empty(),
        RuntimePolicy::Strict,
        Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
    )?;
    let events = [
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(4),
            slot: SlotIdx::ZERO,
            value: Some(deadline_bytes),
            extra: Some(deadline_extra),
            attempt: 1,
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(5),
            step: StepIdx::ZERO,
            attempt: 1,
        },
        JournalEvent::WaitScheduledEvent {
            run,
            seq: EventSeq::new(6),
            step: StepIdx::ZERO,
            attempt: 1,
        },
    ];
    append_events(journal, events)
}

fn write_ask_boundary_events(
    journal: &FjallJournal,
    run: RunId,
    workflow: &CompiledWorkflow,
    artifact: &vb_storage::AcceptedArtifact,
    inputs: Box<[(SlotIdx, SlotValue)]>,
) -> Result<(), String> {
    append_current_admission(
        journal,
        run,
        workflow,
        artifact,
        CapabilitySet::empty(),
        RuntimePolicy::Strict,
        inputs,
    )?;
    let events = [
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(4),
            step: StepIdx::ZERO,
            attempt: 1,
        },
        JournalEvent::AskScheduledEvent {
            run,
            seq: EventSeq::new(5),
            step: StepIdx::ZERO,
            attempt: 1,
        },
    ];
    append_events(journal, events)
}

fn write_ask_boundary_events_with_prompt(
    journal: &FjallJournal,
    run: RunId,
    workflow: &CompiledWorkflow,
    artifact: &vb_storage::AcceptedArtifact,
    prompt: SlotValue,
) -> Result<(), String> {
    let prompt_bytes = encoded_slot_value(prompt)?;
    let prompt_extra =
        encode_slot_written_extra(Taint::Clean, None).map_err(|err| format!("{err:?}"))?;
    let retained_prompt = match &prompt {
        SlotValue::List(_) | SlotValue::Object(_) | SlotValue::Blob(_) => SlotValue::I64(0),
        value => *value,
    };
    append_current_admission(
        journal,
        run,
        workflow,
        artifact,
        CapabilitySet::empty(),
        RuntimePolicy::Strict,
        Box::from([(SlotIdx::ZERO, retained_prompt)]),
    )?;
    let events = [
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(4),
            slot: SlotIdx::ZERO,
            value: Some(prompt_bytes),
            extra: Some(prompt_extra),
            attempt: 1,
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(5),
            step: StepIdx::ZERO,
            attempt: 1,
        },
        JournalEvent::AskScheduledEvent {
            run,
            seq: EventSeq::new(6),
            step: StepIdx::ZERO,
            attempt: 1,
        },
    ];
    append_events(journal, events)
}

fn append_events<const N: usize>(
    journal: &FjallJournal,
    events: [JournalEvent; N],
) -> Result<(), String> {
    for event in events {
        journal
            .append_strict(&event)
            .map_err(|err| err.to_string())?;
    }
    Ok(())
}

fn assert_cannot_resume(
    result: Result<(), RuntimeError>,
    expected_reason: &'static str,
) -> Result<(), String> {
    match result {
        Err(RuntimeError::RecoveryCannotResume { reason }) if reason == expected_reason => Ok(()),
        Err(other) => Err(format!(
            "expected RecoveryCannotResume({expected_reason}), got {other:?}"
        )),
        Ok(()) => Err(format!(
            "expected RecoveryCannotResume({expected_reason}), got Ok(())"
        )),
    }
}

fn assert_product_cannot_resume(
    product: RuntimeRecoveryProduct,
    expected_reason: &'static str,
) -> Result<(), String> {
    match product {
        RuntimeRecoveryProduct::CannotResume(product) if product.reason() == expected_reason => {
            Ok(())
        }
        other => Err(format!(
            "expected typed CannotResume({expected_reason}), got {other:?}"
        )),
    }
}

#[derive(Clone, Copy)]
enum DigestChoice {
    AcceptedArtifact,
    WorkflowSource,
    Exact(WorkflowDigest),
}

fn choose_digest(
    choice: DigestChoice,
    artifact: &vb_storage::admission::AcceptedArtifact,
    workflow: &CompiledWorkflow,
) -> WorkflowDigest {
    match choice {
        DigestChoice::AcceptedArtifact => artifact.digest,
        DigestChoice::WorkflowSource => workflow.digest(),
        DigestChoice::Exact(digest) => digest,
    }
}

fn choose_grants(grants: Option<CapabilitySet>, action: ActionId) -> CapabilitySet {
    match grants {
        Some(value) => value,
        None => action_grants(action),
    }
}

fn choose_action_abi_digest(
    digest: Option<WorkflowDigest>,
    accepted_digest: WorkflowDigest,
) -> WorkflowDigest {
    match digest {
        Some(value) => value,
        None => accepted_digest,
    }
}

fn assert_pending_recovery_rejects(
    run: RunId,
    workflow_digest: DigestChoice,
    artifact_digest: DigestChoice,
    granted_capabilities: Option<CapabilitySet>,
    policy: RuntimePolicy,
    action_abi_digest: Option<WorkflowDigest>,
    expected_reason: &'static str,
) -> Result<(), String> {
    let temp = tempfile::tempdir().map_err(|err| err.to_string())?;
    let action = ActionId::new(0);
    let workflow = action_then_finish_workflow()?;
    let contracts = Box::from([action_contract(action)?]);
    let ticket = pending_ticket(run, action);

    let journal = open_journal(temp.path())?;
    let artifact =
        submit_artifact_with_contracts(&journal, &workflow, RuntimePolicy::Strict, &contracts)
            .map_err(|err| err.to_string())?;
    let accepted_abi_digest = accepted_artifact_action_abi_digest(&artifact, action)?;
    write_pending_action_events_custom(
        &journal,
        AdmissionFixture {
            run,
            workflow_digest: choose_digest(workflow_digest, &artifact, &workflow),
            artifact_digest: choose_digest(artifact_digest, &artifact, &workflow),
            granted_capabilities: choose_grants(granted_capabilities, action),
            policy,
        },
        &workflow,
        &artifact,
        ticket,
        choose_action_abi_digest(action_abi_digest, accepted_abi_digest),
    )?;
    drop(journal);

    let journal = open_journal(temp.path())?;
    let shared = StorageRuntimeJournal::shared_strict(journal);
    let recovered =
        Runtime::new(shard_count(1)?, strict_config(), shared).map_err(|err| err.to_string())?;
    assert_cannot_resume(recovered.recover_and_resume(run), expected_reason)
}

#[test]
fn runtime_submit_drive_persists_recoverable_fjall_pending_action_abi_digest() -> Result<(), String>
{
    let temp = tempfile::tempdir().map_err(|err| err.to_string())?;
    let run = RunId::new(7_700);
    let action = ActionId::new(0);
    let workflow = action_then_finish_workflow()?;
    let contracts = Box::from([action_contract(action)?]);

    let journal = open_journal(temp.path())?;
    let artifact =
        submit_artifact_with_contracts(&journal, &workflow, RuntimePolicy::Strict, &contracts)
            .map_err(|err| err.to_string())?;
    let accepted_digest = accepted_artifact_action_abi_digest(&artifact, action)?;
    velvet_ballistics_workspace_tests::try_assert_ne!(accepted_digest, zero_digest())?;

    let shared = StorageRuntimeJournal::shared_strict(journal.clone());
    let mut runtime =
        Runtime::new(shard_count(1)?, strict_config(), shared).map_err(|err| err.to_string())?;
    runtime
        .submit_direct_with_inputs_grants_and_contracts(
            run,
            workflow,
            Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
            action_grants(action),
            artifact.action_contracts.clone(),
        )
        .map_err(|err| err.to_string())?;
    runtime.tick_all().map_err(|err| err.to_string())?;

    let events = journal
        .events_for_run_full(run)
        .map_err(|err| err.to_string())?;
    let (stored_ticket, stored_digest) = stored_action_schedule(&events, action)?;
    velvet_ballistics_workspace_tests::try_assert_eq!(stored_digest, accepted_digest)?;
    velvet_ballistics_workspace_tests::try_assert_ne!(stored_digest, zero_digest())?;
    drop(runtime);
    drop(journal);

    let journal = open_journal(temp.path())?;
    let shared = StorageRuntimeJournal::shared_strict(journal);
    let mut recovered =
        Runtime::new(shard_count(1)?, strict_config(), shared).map_err(|err| err.to_string())?;
    recovered
        .recover_and_resume(run)
        .map_err(|err| err.to_string())?;
    recovered.tick_all().map_err(|err| err.to_string())?;
    let recovered_ticket = recovered
        .lookup_pending_action_ticket(run, u64::from(StepIdx::ZERO.get()))
        .ok_or_else(|| String::from("expected recovered pending action ticket"))?;
    velvet_ballistics_workspace_tests::try_assert_eq!(recovered_ticket, stored_ticket)?;
    Ok(())
}

#[test]
fn runtime_submit_drive_without_action_abi_authority_fails_before_ticket_persist()
-> Result<(), String> {
    let temp = tempfile::tempdir().map_err(|err| err.to_string())?;
    let run = RunId::new(7_699);
    let workflow = action_then_finish_workflow()?;
    let contracts: Box<[ActionContract]> = Box::from([]);

    let journal = open_journal(temp.path())?;
    let result =
        submit_artifact_with_contracts(&journal, &workflow, RuntimePolicy::Strict, &contracts);
    match result {
        Err(vb_storage::JournalError::ArtifactValidation(
            vb_validate::ValidationError::ActionContractMissing {
                action_id,
                node_index,
            },
        )) => {
            velvet_ballistics_workspace_tests::try_assert_eq!(action_id, 0)?;
            velvet_ballistics_workspace_tests::try_assert_eq!(node_index, 0)?;
        }
        other => {
            return Err(format!(
                "expected ArtifactValidation(ActionContractMissing) at submit, got {other:?}"
            ));
        }
    }
    let events = journal
        .events_for_run_full(run)
        .map_err(|err| err.to_string())?;
    velvet_ballistics_workspace_tests::ensure!(!has_stored_action_schedule(&events))?;
    Ok(())
}

#[test]
fn strict_submit_rejects_unbound_action_abi_before_ticket_persist() -> Result<(), String> {
    let temp = tempfile::tempdir().map_err(|err| err.to_string())?;
    let run = RunId::new(7_698);
    let action = ActionId::new(0);
    let workflow = action_then_finish_workflow()?;
    let accepted_contracts: Box<[ActionContract]> = Box::from([action_contract(action)?]);
    let submitted_contracts: Box<[ActionContract]> =
        Box::from([divergent_action_contract(action)?]);

    let journal = open_journal(temp.path())?;
    let artifact = submit_artifact_with_contracts(
        &journal,
        &workflow,
        RuntimePolicy::Strict,
        &accepted_contracts,
    )
    .map_err(|err| err.to_string())?;
    let expected = accepted_artifact_action_abi_digest(&artifact, action)?;
    let submitted = action_contract_abi_digest(
        submitted_contracts
            .first()
            .ok_or_else(|| String::from("missing submitted action contract"))?,
    )?;
    velvet_ballistics_workspace_tests::try_assert_ne!(expected, submitted)?;

    let shared = StorageRuntimeJournal::shared_strict(journal.clone());
    let mut runtime =
        Runtime::new(shard_count(1)?, strict_config(), shared).map_err(|err| err.to_string())?;
    let result = runtime.submit_direct_with_inputs_grants_and_contracts(
        run,
        workflow,
        Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
        action_grants(action),
        submitted_contracts,
    );
    match result {
        Err(RuntimeError::AdmissionActionAbiDigestMismatch {
            action: rejected_action,
            expected: rejected_expected,
            submitted: rejected_submitted,
        }) => {
            velvet_ballistics_workspace_tests::try_assert_eq!(rejected_action, action)?;
            velvet_ballistics_workspace_tests::try_assert_eq!(rejected_expected, expected)?;
            velvet_ballistics_workspace_tests::try_assert_eq!(rejected_submitted, submitted)?;
        }
        other => {
            return Err(format!(
                "expected AdmissionActionAbiDigestMismatch, got {other:?}"
            ));
        }
    }
    runtime.tick_all().map_err(|err| err.to_string())?;
    let events = journal
        .events_for_run_full(run)
        .map_err(|err| err.to_string())?;
    velvet_ballistics_workspace_tests::ensure!(!has_stored_action_schedule(&events))?;
    Ok(())
}

#[test]
fn recover_and_resume_rejects_source_digest_as_artifact_digest() -> Result<(), String> {
    assert_pending_recovery_rejects(
        RunId::new(7_710),
        DigestChoice::WorkflowSource,
        DigestChoice::WorkflowSource,
        None,
        RuntimePolicy::Strict,
        None,
        "artifact_digest_mismatch",
    )
}

#[test]
fn recover_and_resume_rejects_workflow_source_digest_mismatch() -> Result<(), String> {
    assert_pending_recovery_rejects(
        RunId::new(7_711),
        DigestChoice::Exact(WorkflowDigest::from_bytes([0x71; 32])),
        DigestChoice::AcceptedArtifact,
        None,
        RuntimePolicy::Strict,
        None,
        "workflow_digest_mismatch",
    )
}

#[test]
fn recover_and_resume_rejects_admission_policy_mismatch() -> Result<(), String> {
    assert_pending_recovery_rejects(
        RunId::new(7_712),
        DigestChoice::WorkflowSource,
        DigestChoice::AcceptedArtifact,
        None,
        RuntimePolicy::Journaled,
        None,
        "admission_policy_mismatch",
    )
}

#[test]
fn recover_and_resume_rejects_capability_mismatch() -> Result<(), String> {
    assert_pending_recovery_rejects(
        RunId::new(7_713),
        DigestChoice::WorkflowSource,
        DigestChoice::AcceptedArtifact,
        Some(CapabilitySet::empty()),
        RuntimePolicy::Strict,
        None,
        "admission_capabilities_mismatch",
    )
}

#[test]
fn recover_and_resume_rejects_action_abi_digest_mismatch() -> Result<(), String> {
    assert_pending_recovery_rejects(
        RunId::new(7_714),
        DigestChoice::WorkflowSource,
        DigestChoice::AcceptedArtifact,
        None,
        RuntimePolicy::Strict,
        Some(WorkflowDigest::from_bytes([0x72; 32])),
        "action_abi_digest_mismatch",
    )
}

#[test]
fn recover_and_resume_rehydrates_fjall_pending_action_ticket_after_reopen() -> Result<(), String> {
    let temp = tempfile::tempdir().map_err(|err| err.to_string())?;
    let run = RunId::new(7_701);
    let action = ActionId::new(0);
    let workflow = action_then_finish_workflow()?;
    let contracts = Box::from([action_contract(action)?]);

    let expected_ticket = pending_ticket(run, action);
    let journal = open_journal(temp.path())?;
    let artifact =
        submit_artifact_with_contracts(&journal, &workflow, RuntimePolicy::Strict, &contracts)
            .map_err(|err| err.to_string())?;
    let contract = contracts
        .first()
        .ok_or_else(|| String::from("missing action contract"))?;
    let action_abi_digest = action_contract_abi_digest(contract)?;
    write_pending_action_events(
        &journal,
        run,
        &workflow,
        &artifact,
        expected_ticket,
        action_abi_digest,
    )?;
    drop(journal);

    let journal = open_journal(temp.path())?;
    let shared = StorageRuntimeJournal::shared_strict(journal);
    let mut recovered =
        Runtime::new(shard_count(1)?, strict_config(), shared).map_err(|err| err.to_string())?;
    recovered
        .recover_and_resume(run)
        .map_err(|err| err.to_string())?;
    recovered.tick_all().map_err(|err| err.to_string())?;

    let ticket = recovered
        .lookup_pending_action_ticket(run, u64::from(StepIdx::ZERO.get()))
        .ok_or_else(|| String::from("expected recovered pending action ticket"))?;
    velvet_ballistics_workspace_tests::try_assert_eq!(
        ticket.idempotency_key,
        compute_idempotency_key(ticket.run, ticket.run_attempt, ticket.seq, ticket.action)
    )?;
    velvet_ballistics_workspace_tests::try_assert_eq!(ticket.run, run)?;
    velvet_ballistics_workspace_tests::try_assert_eq!(ticket.step, StepIdx::ZERO)?;
    velvet_ballistics_workspace_tests::try_assert_eq!(ticket.action, action)?;
    velvet_ballistics_workspace_tests::try_assert_eq!(
        ticket.idempotency_key,
        expected_ticket.idempotency_key
    )?;

    recovered
        .fail_action(ticket, ActionFailure::from(ActionFailureCode::InvalidInput))
        .map_err(|err| err.to_string())?;
    recovered.tick_all().map_err(|err| err.to_string())?;

    velvet_ballistics_workspace_tests::try_assert_eq!(
        recovered.counters_snapshot().runs_failed,
        1
    )?;
    velvet_ballistics_workspace_tests::try_assert_eq!(
        recovered.list_active_runs(8, None),
        Vec::new()
    )?;
    Ok(())
}

#[test]
fn recovered_fjall_pending_action_can_complete_after_reopen() -> Result<(), String> {
    let temp = tempfile::tempdir().map_err(|err| err.to_string())?;
    let run = RunId::new(7_702);
    let action = ActionId::new(0);
    let workflow = action_then_finish_workflow()?;
    let contracts = Box::from([action_contract(action)?]);

    let expected_ticket = pending_ticket(run, action);
    let journal = open_journal(temp.path())?;
    let artifact =
        submit_artifact_with_contracts(&journal, &workflow, RuntimePolicy::Strict, &contracts)
            .map_err(|err| err.to_string())?;
    let contract = contracts
        .first()
        .ok_or_else(|| String::from("missing action contract"))?;
    let action_abi_digest = action_contract_abi_digest(contract)?;
    write_pending_action_events(
        &journal,
        run,
        &workflow,
        &artifact,
        expected_ticket,
        action_abi_digest,
    )?;
    drop(journal);

    let journal = open_journal(temp.path())?;
    let shared = StorageRuntimeJournal::shared_strict(journal);
    let mut recovered =
        Runtime::new(shard_count(1)?, strict_config(), shared).map_err(|err| err.to_string())?;
    recovered
        .recover_and_resume(run)
        .map_err(|err| err.to_string())?;
    recovered.tick_all().map_err(|err| err.to_string())?;

    let ticket = recovered
        .lookup_pending_action_ticket(run, u64::from(StepIdx::ZERO.get()))
        .ok_or_else(|| String::from("expected recovered pending action ticket"))?;
    let output = ready_output(SlotIdx::new(1), SlotValue::I64(42))?;
    velvet_ballistics_workspace_tests::try_assert_eq!(
        recovered.complete_action_with_output(ticket, output),
        Ok(())
    )?;
    recovered.tick_all().map_err(|err| err.to_string())?;

    velvet_ballistics_workspace_tests::try_assert_eq!(
        recovered.counters_snapshot().runs_completed,
        1
    )?;
    velvet_ballistics_workspace_tests::try_assert_eq!(
        recovered.list_active_runs(8, None),
        Vec::new()
    )?;
    Ok(())
}

#[test]
fn recover_and_resume_fails_closed_for_store_dependent_fjall_pending_action_after_reopen()
-> Result<(), String> {
    let temp = tempfile::tempdir().map_err(|err| err.to_string())?;
    let run = RunId::new(7_706);
    let action = ActionId::new(0);
    let workflow = action_then_finish_workflow()?;
    let contracts = Box::from([action_contract(action)?]);

    let expected_ticket = pending_ticket(run, action);
    let journal = open_journal(temp.path())?;
    let artifact =
        submit_artifact_with_contracts(&journal, &workflow, RuntimePolicy::Strict, &contracts)
            .map_err(|err| err.to_string())?;
    let contract = contracts
        .first()
        .ok_or_else(|| String::from("missing action contract"))?;
    let action_abi_digest = action_contract_abi_digest(contract)?;
    write_pending_action_events_with_input(
        &journal,
        AdmissionFixture {
            run,
            workflow_digest: workflow.digest(),
            artifact_digest: artifact.digest,
            granted_capabilities: action_grants(action),
            policy: RuntimePolicy::Strict,
        },
        &workflow,
        &artifact,
        expected_ticket,
        action_abi_digest,
        SlotValue::List(ListId::new(0)),
    )?;
    drop(journal);

    let journal = open_journal(temp.path())?;
    let shared = StorageRuntimeJournal::shared_strict(journal);
    let recovered =
        Runtime::new(shard_count(1)?, strict_config(), shared).map_err(|err| err.to_string())?;
    assert_product_cannot_resume(
        recovered
            .recover_product(run)
            .map_err(|err| err.to_string())?,
        "store_missing",
    )?;
    assert_cannot_resume(recovered.recover_and_resume(run), "store_missing")?;
    velvet_ballistics_workspace_tests::try_assert_eq!(
        recovered.list_active_runs(8, None),
        Vec::new()
    )?;
    Ok(())
}

#[test]
fn recovered_fjall_wait_timer_resumes_after_reopen() -> Result<(), String> {
    let temp = tempfile::tempdir().map_err(|err| err.to_string())?;
    let run = RunId::new(7_703);
    let workflow = wait_then_finish_workflow()?;
    let contracts: Box<[ActionContract]> = Box::from([]);

    let journal = open_journal(temp.path())?;
    let artifact =
        submit_artifact_with_contracts(&journal, &workflow, RuntimePolicy::Strict, &contracts)
            .map_err(|err| err.to_string())?;
    write_wait_boundary_events(&journal, run, &workflow, &artifact)?;
    drop(journal);

    let journal = open_journal(temp.path())?;
    let shared = StorageRuntimeJournal::shared_strict(journal);
    let mut recovered =
        Runtime::new(shard_count(1)?, strict_config(), shared).map_err(|err| err.to_string())?;

    match recovered
        .recover_product(run)
        .map_err(|err| format!("recover_product: {err:?}"))?
    {
        RuntimeRecoveryProduct::Resumable(product) => {
            velvet_ballistics_workspace_tests::try_assert_eq!(
                product.boundary_kind(),
                RecoveredRunBoundaryKind::WaitingTimer
            )?;
        }
        other => {
            return Err(format!(
                "expected waiting-timer resumable product, got {other:?}"
            ));
        }
    }
    recovered
        .recover_and_resume(run)
        .map_err(|err| format!("recover_and_resume: {err:?}"))?;
    recovered.tick_all().map_err(|err| err.to_string())?;
    recovered.tick_all().map_err(|err| err.to_string())?;
    velvet_ballistics_workspace_tests::try_assert_eq!(
        recovered.counters_snapshot().runs_completed,
        1
    )?;
    velvet_ballistics_workspace_tests::try_assert_eq!(
        recovered.list_active_runs(8, None),
        Vec::new()
    )?;
    Ok(())
}

#[test]
fn recovered_fjall_open_ask_can_answer_after_reopen() -> Result<(), String> {
    let temp = tempfile::tempdir().map_err(|err| err.to_string())?;
    let run = RunId::new(7_704);
    let workflow = ask_then_finish_workflow()?;
    let contracts: Box<[ActionContract]> = Box::from([]);

    let journal = open_journal(temp.path())?;
    let artifact =
        submit_artifact_with_contracts(&journal, &workflow, RuntimePolicy::Strict, &contracts)
            .map_err(|err| err.to_string())?;
    write_ask_boundary_events(
        &journal,
        run,
        &workflow,
        &artifact,
        Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
    )?;
    drop(journal);

    let journal = open_journal(temp.path())?;
    let shared = StorageRuntimeJournal::shared_strict(journal);
    let mut recovered =
        Runtime::new(shard_count(1)?, strict_config(), shared).map_err(|err| err.to_string())?;

    match recovered
        .recover_product(run)
        .map_err(|err| err.to_string())?
    {
        RuntimeRecoveryProduct::Resumable(product) => {
            velvet_ballistics_workspace_tests::try_assert_eq!(
                product.boundary_kind(),
                RecoveredRunBoundaryKind::OpenAsk
            )?;
        }
        other => {
            return Err(format!(
                "expected open-ask resumable product, got {other:?}"
            ));
        }
    }
    recovered
        .recover_and_resume(run)
        .map_err(|err| err.to_string())?;
    recovered.tick_all().map_err(|err| err.to_string())?;
    let ticket = recovered
        .lookup_pending_ask_ticket(run, StepIdx::ZERO)
        .ok_or("recovered open ask must issue its persisted ticket")?;
    drop(recovered);

    let journal = open_journal(temp.path())?;
    let shared = StorageRuntimeJournal::shared_strict(journal);
    let mut recovered_again =
        Runtime::new(shard_count(1)?, strict_config(), shared).map_err(|err| err.to_string())?;
    recovered_again
        .recover_and_resume(run)
        .map_err(|err| err.to_string())?;
    recovered_again.tick_all().map_err(|err| err.to_string())?;
    let repeated_ticket = recovered_again
        .lookup_pending_ask_ticket(run, StepIdx::ZERO)
        .ok_or("reopened ask must issue its persisted ticket")?;
    velvet_ballistics_workspace_tests::try_assert_eq!(
        ticket,
        repeated_ticket,
        "recovery must preserve AskScheduled seq"
    )?;
    let answer = vb_runtime::shard::AskAnswer::with_encoded_len(
        repeated_ticket,
        SlotIdx::new(1),
        SlotValue::I64(99),
        Taint::Clean,
        1,
    );
    recovered_again
        .answer_ask(answer)
        .map_err(|err| err.to_string())?;
    recovered_again.tick_all().map_err(|err| err.to_string())?;

    velvet_ballistics_workspace_tests::try_assert_eq!(
        recovered_again.counters_snapshot().runs_completed,
        1
    )?;
    velvet_ballistics_workspace_tests::try_assert_eq!(
        recovered_again.list_active_runs(8, None),
        Vec::new()
    )?;
    Ok(())
}

#[test]
fn recovered_fjall_open_ask_with_scalar_prompt_can_answer_after_reopen() -> Result<(), String> {
    let temp = tempfile::tempdir().map_err(|err| err.to_string())?;
    let run = RunId::new(7_707);
    let workflow = ask_then_finish_workflow()?;
    let contracts: Box<[ActionContract]> = Box::from([]);

    let journal = open_journal(temp.path())?;
    let artifact =
        submit_artifact_with_contracts(&journal, &workflow, RuntimePolicy::Strict, &contracts)
            .map_err(|err| err.to_string())?;
    write_ask_boundary_events_with_prompt(&journal, run, &workflow, &artifact, SlotValue::I64(11))?;
    drop(journal);

    let journal = open_journal(temp.path())?;
    let shared = StorageRuntimeJournal::shared_strict(journal);
    let mut recovered =
        Runtime::new(shard_count(1)?, strict_config(), shared).map_err(|err| err.to_string())?;

    match recovered
        .recover_product(run)
        .map_err(|err| err.to_string())?
    {
        RuntimeRecoveryProduct::Resumable(product) => {
            velvet_ballistics_workspace_tests::try_assert_eq!(
                product.boundary_kind(),
                RecoveredRunBoundaryKind::OpenAsk
            )?;
        }
        other => {
            return Err(format!(
                "expected scalar open-ask resumable product, got {other:?}"
            ));
        }
    }
    recovered
        .recover_and_resume(run)
        .map_err(|err| err.to_string())?;
    recovered.tick_all().map_err(|err| err.to_string())?;
    let ticket = recovered
        .lookup_pending_ask_ticket(run, StepIdx::ZERO)
        .ok_or("recovered open ask must issue its persisted ticket")?;
    let answer = vb_runtime::shard::AskAnswer::with_encoded_len(
        ticket,
        SlotIdx::new(1),
        SlotValue::I64(101),
        Taint::Clean,
        1,
    );
    recovered
        .answer_ask(answer)
        .map_err(|err| err.to_string())?;
    recovered.tick_all().map_err(|err| err.to_string())?;

    velvet_ballistics_workspace_tests::try_assert_eq!(
        recovered.counters_snapshot().runs_completed,
        1
    )?;
    velvet_ballistics_workspace_tests::try_assert_eq!(
        recovered.list_active_runs(8, None),
        Vec::new()
    )?;
    Ok(())
}

#[test]
fn recover_and_resume_fails_closed_for_store_dependent_fjall_open_ask_after_reopen()
-> Result<(), String> {
    let temp = tempfile::tempdir().map_err(|err| err.to_string())?;
    let run = RunId::new(7_708);
    let workflow = ask_then_finish_workflow()?;
    let contracts: Box<[ActionContract]> = Box::from([]);

    let journal = open_journal(temp.path())?;
    let artifact =
        submit_artifact_with_contracts(&journal, &workflow, RuntimePolicy::Strict, &contracts)
            .map_err(|err| err.to_string())?;
    write_ask_boundary_events_with_prompt(
        &journal,
        run,
        &workflow,
        &artifact,
        SlotValue::List(ListId::new(0)),
    )?;
    drop(journal);

    let journal = open_journal(temp.path())?;
    let shared = StorageRuntimeJournal::shared_strict(journal);
    let recovered =
        Runtime::new(shard_count(1)?, strict_config(), shared).map_err(|err| err.to_string())?;
    assert_product_cannot_resume(
        recovered
            .recover_product(run)
            .map_err(|err| err.to_string())?,
        "store_missing",
    )?;
    assert_cannot_resume(recovered.recover_and_resume(run), "store_missing")?;
    velvet_ballistics_workspace_tests::try_assert_eq!(
        recovered.list_active_runs(8, None),
        Vec::new()
    )?;
    Ok(())
}

#[test]
fn recovered_fjall_timed_ask_can_answer_after_reopen() -> Result<(), String> {
    let temp = tempfile::tempdir().map_err(|err| err.to_string())?;
    let run = RunId::new(7_705);
    let workflow = timed_ask_then_finish_workflow()?;
    let contracts: Box<[ActionContract]> = Box::from([]);

    let journal = open_journal(temp.path())?;
    let artifact =
        submit_artifact_with_contracts(&journal, &workflow, RuntimePolicy::Strict, &contracts)
            .map_err(|err| err.to_string())?;
    write_ask_boundary_events(
        &journal,
        run,
        &workflow,
        &artifact,
        Box::from([
            (SlotIdx::ZERO, SlotValue::I64(0)),
            (SlotIdx::new(1), SlotValue::I64(0)),
        ]),
    )?;
    drop(journal);

    let journal = open_journal(temp.path())?;
    let shared = StorageRuntimeJournal::shared_strict(journal);
    let mut recovered =
        Runtime::new(shard_count(1)?, strict_config(), shared).map_err(|err| err.to_string())?;

    match recovered
        .recover_product(run)
        .map_err(|err| err.to_string())?
    {
        RuntimeRecoveryProduct::Resumable(product) => {
            velvet_ballistics_workspace_tests::try_assert_eq!(
                product.boundary_kind(),
                RecoveredRunBoundaryKind::TimedAsk
            )?;
        }
        other => {
            return Err(format!(
                "expected timed-ask resumable product, got {other:?}"
            ));
        }
    }
    recovered
        .recover_and_resume(run)
        .map_err(|err| err.to_string())?;
    recovered.tick_all().map_err(|err| err.to_string())?;
    let ticket = recovered
        .lookup_pending_ask_ticket(run, StepIdx::ZERO)
        .ok_or("recovered timed ask must issue its persisted ticket")?;
    let answer = vb_runtime::shard::AskAnswer::with_encoded_len(
        ticket,
        SlotIdx::new(2),
        SlotValue::I64(77),
        Taint::Clean,
        1,
    );
    recovered
        .answer_ask(answer)
        .map_err(|err| err.to_string())?;
    recovered.tick_all().map_err(|err| err.to_string())?;

    velvet_ballistics_workspace_tests::try_assert_eq!(
        recovered.counters_snapshot().runs_completed,
        1
    )?;
    velvet_ballistics_workspace_tests::try_assert_eq!(
        recovered.list_active_runs(8, None),
        Vec::new()
    )?;
    Ok(())
}

struct StoreMissingProbe {
    product: RuntimeRecoveryProduct,
    storage_requires_value_store: bool,
}

fn storage_seed_requires_value_store(
    journal: &Arc<FjallJournal>,
    run: RunId,
) -> Result<bool, String> {
    let events = journal
        .events_for_run_full(run)
        .map_err(|err| err.to_string())?;
    let product = vb_storage::recovery::recover_runtime_frame_seed_from_events(&events)
        .map_err(|err| format!("typed storage recovery failed: {err}"))?;
    Ok(product.seed().slots.iter().any(|entry| {
        matches!(
            entry.value,
            SlotValue::List(_) | SlotValue::Object(_) | SlotValue::Blob(_)
        )
    }))
}

fn recover_store_missing_probe(
    input_value: SlotValue,
    run: RunId,
) -> Result<StoreMissingProbe, String> {
    let temp = tempfile::tempdir().map_err(|err| err.to_string())?;
    let workflow = action_then_finish_workflow()?;
    let contracts = Box::from([action_contract(ActionId::new(0))?]);

    let journal = open_journal(temp.path())?;
    let artifact =
        submit_artifact_with_contracts(&journal, &workflow, RuntimePolicy::Strict, &contracts)
            .map_err(|err| err.to_string())?;
    let ticket = pending_ticket(run, ActionId::new(0));
    let contract = contracts
        .first()
        .ok_or_else(|| String::from("missing action contract"))?;
    let action_abi_digest = action_contract_abi_digest(contract)?;
    write_pending_action_events_with_input(
        &journal,
        AdmissionFixture {
            run,
            workflow_digest: workflow.digest(),
            artifact_digest: artifact.digest,
            granted_capabilities: action_grants(ActionId::new(0)),
            policy: RuntimePolicy::Strict,
        },
        &workflow,
        &artifact,
        ticket,
        action_abi_digest,
        input_value,
    )?;
    drop(journal);

    let journal = open_journal(temp.path())?;
    let storage_requires_value_store = storage_seed_requires_value_store(&journal, run)?;
    let shared = StorageRuntimeJournal::shared_strict(journal.clone());
    let recovered =
        Runtime::new(shard_count(1)?, strict_config(), shared).map_err(|err| err.to_string())?;
    let product = recovered
        .recover_product(run)
        .map_err(|err| err.to_string())?;
    Ok(StoreMissingProbe {
        product,
        storage_requires_value_store,
    })
}

fn assert_storage_typed_witness_carries_through(
    journal: &Arc<FjallJournal>,
    run: RunId,
    expected_reason: &'static str,
    assert_storage_flag: impl Fn(&vb_storage::recovery::RecoveryCannotResumeState) -> bool,
) -> Result<(), String> {
    let events = journal
        .events_for_run_full(run)
        .map_err(|err| err.to_string())?;
    let typed_product = vb_storage::recovery::recover_runtime_frame_seed_from_events(&events)
        .map_err(|err| format!("typed storage recovery failed: {err}"))?;
    let state = typed_product.cannot_resume_state();
    if !assert_storage_flag(&state) {
        return Err(format!(
            "typed storage `RecoveryFrameSeedProduct` witness missing flag for \
             cannot-resume reason {expected_reason:?}: state={state:?}"
        ));
    }
    Ok(())
}

#[test]
fn runtime_recover_product_cannot_resume_witness_carries_through_for_store_missing()
-> Result<(), String> {
    let list = recover_store_missing_probe(SlotValue::List(ListId::new(0)), RunId::new(7_710))?;
    if !list.storage_requires_value_store {
        return Err(String::from(
            "expected storage-recovered List run to carry a value-store-required slot value",
        ));
    }
    match list.product {
        RuntimeRecoveryProduct::CannotResume(product) => {
            if product.reason() != "store_missing" {
                return Err(format!(
                    "expected CannotResume(store_missing) for List run, got reason {:?}",
                    product.reason()
                ));
            }
            if !product.state().store_missing {
                return Err(String::from(
                    "runtime CannotResume witness dropped the store_missing flag for the List run",
                ));
            }
        }
        other => {
            return Err(format!(
                "expected CannotResume(store_missing) for List run, got {other:?}"
            ));
        }
    }

    let scalar = recover_store_missing_probe(SlotValue::I64(101), RunId::new(7_713))?;
    if scalar.storage_requires_value_store {
        return Err(String::from(
            "expected storage-recovered scalar run to carry NO value-store-required slot value",
        ));
    }
    if !scalar.product.is_resumable() {
        return Err(format!(
            "expected Resumable for scalar-only run (store_missing refined away), got {:?}",
            scalar.product
        ));
    }
    Ok(())
}

#[test]
fn runtime_recover_product_refines_pending_timers_to_resumable_timer() -> Result<(), String> {
    let temp = tempfile::tempdir().map_err(|err| err.to_string())?;
    let run = RunId::new(7_711);
    let workflow = wait_then_finish_workflow()?;
    let contracts: Box<[ActionContract]> = Box::from([]);

    let journal = open_journal(temp.path())?;
    let artifact =
        submit_artifact_with_contracts(&journal, &workflow, RuntimePolicy::Strict, &contracts)
            .map_err(|err| err.to_string())?;
    write_wait_boundary_events(&journal, run, &workflow, &artifact)?;
    drop(journal);

    let journal = open_journal(temp.path())?;
    let shared = StorageRuntimeJournal::shared_strict(journal.clone());
    let recovered =
        Runtime::new(shard_count(1)?, strict_config(), shared).map_err(|err| err.to_string())?;

    let product = recovered
        .recover_product(run)
        .map_err(|err| err.to_string())?;
    match product {
        RuntimeRecoveryProduct::Resumable(product) => {
            velvet_ballistics_workspace_tests::try_assert_eq!(
                product.boundary_kind(),
                RecoveredRunBoundaryKind::WaitingTimer
            )?;
        }
        other => {
            return Err(format!(
                "expected waiting-timer resumable product, got {other:?}"
            ));
        }
    }
    assert_storage_typed_witness_carries_through(&journal, run, "pending_timers", |state| {
        state.pending_timers
    })?;
    Ok(())
}

#[test]
fn runtime_recover_product_refines_pending_asks_to_resumable_timer() -> Result<(), String> {
    let temp = tempfile::tempdir().map_err(|err| err.to_string())?;
    let run = RunId::new(7_712);
    let workflow = timed_ask_then_finish_workflow()?;
    let contracts: Box<[ActionContract]> = Box::from([]);

    let journal = open_journal(temp.path())?;
    let artifact =
        submit_artifact_with_contracts(&journal, &workflow, RuntimePolicy::Strict, &contracts)
            .map_err(|err| err.to_string())?;
    write_ask_boundary_events(
        &journal,
        run,
        &workflow,
        &artifact,
        Box::from([
            (SlotIdx::ZERO, SlotValue::I64(0)),
            (SlotIdx::new(1), SlotValue::I64(0)),
        ]),
    )?;
    drop(journal);

    let journal = open_journal(temp.path())?;
    let shared = StorageRuntimeJournal::shared_strict(journal.clone());
    let recovered =
        Runtime::new(shard_count(1)?, strict_config(), shared).map_err(|err| err.to_string())?;

    let product = recovered
        .recover_product(run)
        .map_err(|err| err.to_string())?;
    match product {
        RuntimeRecoveryProduct::Resumable(product) => {
            velvet_ballistics_workspace_tests::try_assert_eq!(
                product.boundary_kind(),
                RecoveredRunBoundaryKind::TimedAsk
            )?;
        }
        other => {
            return Err(format!(
                "expected timed-ask resumable product, got {other:?}"
            ));
        }
    }
    assert_storage_typed_witness_carries_through(&journal, run, "pending_asks", |state| {
        state.pending_asks
    })?;
    Ok(())
}

#[test]
fn runtime_records_actual_action_abi_at_schedule_boundary() -> Result<(), String> {
    let temp = tempfile::tempdir().map_err(|err| err.to_string())?;
    let run = RunId::new(7_801);
    let action = ActionId::new(0);
    let workflow = action_then_finish_workflow()?;
    let contracts = Box::from([action_contract(action)?]);

    let journal = open_journal(temp.path())?;
    let _artifact =
        submit_artifact_with_contracts(&journal, &workflow, RuntimePolicy::Strict, &contracts)
            .map_err(|err| err.to_string())?;
    let contract = contracts
        .first()
        .ok_or_else(|| String::from("missing action contract"))?;
    let expected_digest = action_contract_abi_digest(contract)?;

    let shared = StorageRuntimeJournal::shared_strict(journal.clone());
    let mut runtime =
        Runtime::new(shard_count(1)?, strict_config(), shared).map_err(|err| err.to_string())?;
    runtime
        .submit_direct_with_inputs_grants_and_contracts(
            run,
            workflow,
            Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
            action_grants(action),
            contracts,
        )
        .map_err(|err| err.to_string())?;
    runtime.tick_all().map_err(|err| err.to_string())?;

    let events = journal
        .events_for_run_full(run)
        .map_err(|err| err.to_string())?;
    let (ticket, stored_digest) = stored_action_schedule(&events, action)?;
    velvet_ballistics_workspace_tests::try_assert_eq!(ticket.action, action)?;
    velvet_ballistics_workspace_tests::try_assert_eq!(stored_digest, expected_digest)?;
    velvet_ballistics_workspace_tests::try_assert_ne!(stored_digest, zero_digest())?;

    Ok(())
}

fn ask_with_list_input_workflow() -> Result<CompiledWorkflow, String> {
    workflow_from_parts_with_inputs(
        "fjall_owned_arena_ask_recovery",
        Box::from([CompiledInputSlot {
            slot: SlotIdx::ZERO,
            kind: InputSlotKind::List,
            constraint: CompiledInputConstraint::required(),
        }]),
        Box::from([
            node(
                0,
                Some(1),
                Some(1),
                CompiledNodeKind::Ask {
                    prompt: SlotIdx::ZERO,
                    timeout_slot: None.into(),
                },
            ),
            node(
                1,
                None,
                Some(2),
                CompiledNodeKind::AskResume {
                    answer: SlotIdx::new(1),
                },
            ),
            node(
                2,
                None,
                None,
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(1),
                },
            ),
        ]),
        Box::from([]),
        2,
    )
}

#[test]
fn recovered_fjall_owned_arena_ask_resumes_after_reopen() -> Result<(), String> {
    use vb_core::root_bundle::OwnedRootBundle;
    use vb_core::value_store::ValueStore;

    let temp = tempfile::tempdir().map_err(|err| err.to_string())?;
    let run = RunId::new(7_714);
    let workflow = ask_with_list_input_workflow()?;

    let mut arenas = ValueStore::with_max_slots(workflow.resource_contract().max_slots);
    let root = arenas
        .insert_list(Box::from([SlotValue::I64(1), SlotValue::I64(2)]))
        .map_err(|err| format!("{err:?}"))?;
    let bundle = OwnedRootBundle::new(
        Box::from([(SlotIdx::ZERO, SlotValue::List(root), Taint::Clean)]),
        arenas.checkpoint_v1(),
        &workflow,
    )
    .map_err(|err| format!("{err:?}"))?;

    let artifact =
        vb_storage::admission::prepare_compiled_artifact(&workflow, RuntimePolicy::Strict, &[])
            .map_err(|err| format!("{err}"))?;
    let source_bytes = b"fjall-owned-arena-ask-recovery-source";
    let source = vb_storage::WorkflowSourceRecord {
        digest: WorkflowDigest::from_bytes(blake3::hash(source_bytes).into()),
        source: source_bytes.to_vec(),
    };
    let record = vb_storage::OwnedRunInputsRecordV1::new(
        run,
        artifact.digest,
        source.digest,
        &bundle,
        &workflow,
    )
    .map_err(|err| format!("{err}"))?;
    let header = vb_storage::RunHeaderRecord {
        run,
        workflow_id: vb_core::WorkflowId::new(0),
        compiled_digest: workflow.digest(),
        status: 0,
        accepted_at_ms: u64::try_from(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|error| error.to_string())?
                .as_millis(),
        )
        .map_err(|error| error.to_string())?,
    };
    let submission = vb_storage::RunSubmission::owned(source, artifact.clone(), record, header)
        .map_err(|err| format!("{err}"))?;

    let journal = open_journal(temp.path())?;
    journal
        .commit_run_submission(&submission, RuntimePolicy::Strict)
        .map_err(|err| format!("{err}"))?;
    let first_seq = journal
        .events_for_run_full(run)
        .map_err(|error| error.to_string())?
        .last()
        .and_then(|event| event.seq().get().checked_add(1))
        .ok_or_else(|| String::from("submission event sequence missing or exhausted"))?;
    let second_seq = first_seq
        .checked_add(1)
        .ok_or_else(|| String::from("submission event sequence exhausted"))?;
    let suspend = [
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(first_seq),
            step: StepIdx::ZERO,
            attempt: 1,
        },
        JournalEvent::AskScheduledEvent {
            run,
            seq: EventSeq::new(second_seq),
            step: StepIdx::ZERO,
            attempt: 1,
        },
    ];
    append_events(&journal, suspend)?;
    drop(journal);

    let journal = open_journal(temp.path())?;
    let shared = StorageRuntimeJournal::shared_strict(journal);
    let mut recovered =
        Runtime::new(shard_count(1)?, strict_config(), shared).map_err(|err| err.to_string())?;

    match recovered
        .recover_product(run)
        .map_err(|err| format!("{err:?}"))?
    {
        RuntimeRecoveryProduct::Resumable(product) => {
            velvet_ballistics_workspace_tests::try_assert_eq!(
                product.boundary_kind(),
                RecoveredRunBoundaryKind::OpenAsk
            )?;
        }
        other => {
            return Err(format!(
                "expected owned-arena open-ask resumable product, got {other:?}"
            ));
        }
    }
    recovered
        .recover_and_resume(run)
        .map_err(|err| format!("{err:?}"))?;
    recovered.tick_all().map_err(|err| format!("{err:?}"))?;
    let ticket = recovered
        .lookup_pending_ask_ticket(run, StepIdx::ZERO)
        .ok_or("recovered owned-arena ask must issue its persisted ticket")?;
    let answer = vb_runtime::shard::AskAnswer::with_encoded_len(
        ticket,
        SlotIdx::new(1),
        SlotValue::I64(55),
        Taint::Clean,
        1,
    );
    recovered
        .answer_ask(answer)
        .map_err(|err| err.to_string())?;
    recovered.tick_all().map_err(|err| err.to_string())?;

    velvet_ballistics_workspace_tests::try_assert_eq!(
        recovered.counters_snapshot().runs_completed,
        1
    )?;
    velvet_ballistics_workspace_tests::try_assert_eq!(
        recovered.list_active_runs(8, None),
        Vec::new()
    )?;
    Ok(())
}

fn chain_then_finish_workflow() -> Result<CompiledWorkflow, String> {
    let mut nodes = Vec::new();
    for index in 0..33_u16 {
        nodes.push(node(
            index,
            Some(0),
            Some(index.saturating_add(1)),
            CompiledNodeKind::SetConst {
                value: ConstIdx::new(0),
            },
        ));
    }
    nodes.push(node(
        33,
        None,
        None,
        CompiledNodeKind::Finish {
            result: SlotIdx::ZERO,
        },
    ));
    workflow_from_parts_with_inputs(
        "fjall_bound_gate_recovery",
        Box::from([]),
        nodes.into_boxed_slice(),
        Box::from([ConstValue::I64(0)]),
        1,
    )
}

fn gate_digest(byte: u8) -> GateDigest {
    GateDigest::from_bytes([byte; 32])
}

fn person(value: &str) -> Result<ApproverId, String> {
    ApproverId::new(value.to_string()).ok_or_else(|| String::from("invalid approver"))
}

fn bound_gate(
    run: RunId,
    artifact_digest: vb_core::WorkflowDigest,
    policy_digest: vb_core::WorkflowDigest,
) -> Result<BoundManualGate, String> {
    let role = ApproverRole::new(String::from("deploy-approver"))
        .ok_or_else(|| String::from("invalid role"))?;
    let input_digest =
        vb_storage::inputs::compute_input_digest(&[]).map_err(|err| format!("{err:?}"))?;
    Ok(BoundManualGate {
        gate: ManualGate {
            id: GateId::new(7),
            run,
            action: ActionId::new(1),
            risk: RiskClass::High,
            compensatable: false,
            required_role: role,
            separation_of_duties: SeparationOfDuties::DistinctFromRequester,
            evidence_bundle_digest: gate_digest(1),
            prompt_digest: gate_digest(2),
            timeout_ms: 60_000,
            escalation_policy_digest: gate_digest(3),
            break_glass_allowed: true,
            approval_reason_required: true,
        },
        binding: GateBinding {
            artifact_digest: GateDigest::from_bytes(artifact_digest.as_bytes()),
            policy_digest: GateDigest::from_bytes(policy_digest.as_bytes()),
            input_digest: GateDigest::from_bytes(input_digest.as_bytes()),
            attempt: 1,
        },
    })
}

#[test]
fn runtime_recovers_bound_gate_and_blocks_resume_after_fjall_reopen() -> Result<(), String> {
    let temp = tempfile::tempdir().map_err(|err| err.to_string())?;
    let run = RunId::new(8_801);
    let workflow = chain_then_finish_workflow()?;

    let journal = open_journal(temp.path())?;
    let artifact =
        submit_artifact_with_contracts(&journal, &workflow, RuntimePolicy::Strict, &Box::from([]))
            .map_err(|err| err.to_string())?;
    let shared = StorageRuntimeJournal::shared_strict(journal.clone());
    let mut runtime =
        Runtime::new(shard_count(1)?, strict_config(), shared).map_err(|err| err.to_string())?;
    runtime
        .submit_direct_with_grants_and_contracts(
            run,
            workflow,
            CapabilitySet::empty(),
            Box::from([]),
        )
        .map_err(|err| err.to_string())?;
    runtime.tick_all().map_err(|err| err.to_string())?;
    runtime
        .open_bound_gate(
            run,
            bound_gate(run, artifact.digest, artifact.policy_digest)?,
            0,
            person("bob")?,
        )
        .map_err(|err| err.to_string())?;
    runtime.tick_all().map_err(|err| err.to_string())?;
    drop(runtime);
    drop(journal);

    let journal = open_journal(temp.path())?;
    let shared = StorageRuntimeJournal::shared_strict(journal);
    let mut recovered =
        Runtime::new(shard_count(1)?, strict_config(), shared).map_err(|err| err.to_string())?;
    recovered
        .recover_and_resume(run)
        .map_err(|err| err.to_string())?;
    recovered.tick_all().map_err(|err| err.to_string())?;

    recovered.resume_run(run).map_err(|err| err.to_string())?;
    let err = match recovered.tick_all() {
        Err(err) => err,
        Ok(_) => {
            return Err(String::from(
                "resume must not bypass a recovered bound gate",
            ));
        }
    };
    velvet_ballistics_workspace_tests::ensure!(matches!(
        err,
        RuntimeError::GateOpenBlocksResume { run: blocked, gate }
            if blocked == run && gate == GateId::new(7)
    ))?;
    Ok(())
}

fn gate_approval(gate: &BoundManualGate, decided_at_ms: u64) -> Result<GateDecisionInput, String> {
    Ok(GateDecisionInput {
        gate: gate.gate.id,
        decision: GateDecision::Approve,
        approver: person("alice")?,
        approver_role: gate.gate.required_role.clone(),
        requester: person("bob")?,
        reason: Some(String::from("reviewed deployment evidence")),
        evidence_shown: true,
        evidence_bundle_digest: gate.gate.evidence_bundle_digest,
        delegated_to: None,
        break_glass_justification: None,
        decided_at_ms,
    })
}

fn started_steps(events: &[JournalEvent]) -> Vec<u16> {
    events
        .iter()
        .filter_map(|event| match event {
            JournalEvent::StepStarted { step, .. } => Some(step.get()),
            _ => None,
        })
        .collect()
}

fn check_approval_suffix(before: &[JournalEvent], after: &[JournalEvent]) -> Result<(), String> {
    use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

    let suffix = after.strip_prefix(before).ok_or("journal prefix changed")?;
    try_assert_eq!(
        started_steps(suffix).first().copied(),
        Some(16),
        "first step after approval"
    )?;
    ensure!(
        suffix.iter().any(|event| matches!(
            event,
            JournalEvent::GateDecisionBoundEvent { record, .. }
                if record.record.outcome == GateOutcome::Approved
        )),
        "missing bound approval"
    )?;
    ensure!(
        suffix
            .iter()
            .any(|event| matches!(event, JournalEvent::RunResumed { .. })),
        "missing run resume"
    )
}

fn check_bound_gate_approval(reopen: bool) -> Result<(), Box<dyn std::error::Error>> {
    use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

    let temp = tempfile::tempdir()?;
    let run = RunId::new(8_802);
    let workflow = chain_then_finish_workflow()?;
    let mut journal = open_journal(temp.path())?;
    let artifact =
        submit_artifact_with_contracts(&journal, &workflow, RuntimePolicy::Strict, &Box::from([]))?;
    let gate = bound_gate(run, artifact.digest, artifact.policy_digest)?;
    let shared = StorageRuntimeJournal::shared_strict(journal.clone());
    let mut runtime = Runtime::new(shard_count(1)?, strict_config(), shared)?;
    runtime.submit_direct_with_grants_and_contracts(
        run,
        workflow,
        CapabilitySet::empty(),
        Box::from([]),
    )?;
    runtime.tick_all()?;

    let now_ms = u64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis())?;
    let opened_ms = now_ms.checked_sub(100).ok_or("clock before 100 ms")?;
    let approval = gate_approval(&gate, now_ms)?;
    runtime.open_bound_gate(run, gate, opened_ms, approval.requester.clone())?;
    runtime.tick_all()?;
    let before = journal.events_for_run_full(run)?;
    try_assert_eq!(started_steps(&before), (0..16_u16).collect::<Vec<_>>())?;
    if reopen {
        drop(runtime);
        drop(journal);
        journal = open_journal(temp.path())?;
        let shared = StorageRuntimeJournal::shared_strict(journal.clone());
        runtime = Runtime::new(shard_count(1)?, strict_config(), shared)?;
        runtime.recover_and_resume(run)?;
        runtime.tick_all()?;
        ensure!(
            journal.events_for_run_full(run)? == before,
            "recovery changed the paused journal"
        )?;
    }

    runtime.submit_bound_gate_decision(run, approval)?;
    let resumed = runtime.tick_all();
    check_approval_suffix(&before, &journal.events_for_run_full(run)?)?;
    resumed?;

    runtime.tick_all()?;
    let events = journal.events_for_run_full(run)?;
    try_assert_eq!(started_steps(&events), (0..=33_u16).collect::<Vec<_>>())?;
    ensure!(matches!(
        events.last(),
        Some(JournalEvent::RunFinished { .. })
    ))?;
    ensure!(
        !events
            .iter()
            .any(|event| matches!(event, JournalEvent::RunFailedEvent { .. }))
    )?;
    Ok(())
}

#[test]
fn bound_gate_approval_continues_after_last_success_live() -> Result<(), Box<dyn std::error::Error>>
{
    check_bound_gate_approval(false)
}

#[test]
fn bound_gate_approval_continues_after_last_success_across_fjall_reopen()
-> Result<(), Box<dyn std::error::Error>> {
    check_bound_gate_approval(true)
}

#[test]
fn pending_action_with_wrong_output_is_refused_without_installation()
-> Result<(), Box<dyn std::error::Error>> {
    replay_pending_output(false)?;
    replay_pending_output(true)
}

#[test]
fn pending_output_replays_tlc_recovery() -> Result<(), Box<dyn std::error::Error>> {
    use velvet_ballistics_workspace_tests::try_assert_eq;
    let fixture = include_str!("fixtures/pending_output.txt");
    let cases = [
        ("Valid|Resumable|Unchanged", false),
        ("WrongOutput|Refused|Unchanged", true),
    ];
    let mut rows = fixture.split_terminator('\n');
    for (expected, corrupt) in cases {
        try_assert_eq!(rows.next(), Some(expected))?;
        replay_pending_output(corrupt)?;
    }
    try_assert_eq!(rows.next(), None)?;
    Ok(())
}

enum PendingOutcome {
    ReadOnly,
    Resume,
    Refused(&'static str),
}

fn replay_pending_output(corrupt: bool) -> Result<(), Box<dyn std::error::Error>> {
    // PendingOutput.Recover skips successful installation at the cold cut.
    let expected = if corrupt {
        PendingOutcome::Refused("pending_actions")
    } else {
        PendingOutcome::ReadOnly
    };
    check_pending_schedule(corrupt, false, expected)
}

#[test]
fn pending_action_abi_mismatch_precedes_wrong_output() -> Result<(), Box<dyn std::error::Error>> {
    use PendingOutcome::{Refused, Resume};
    let cases = [
        (false, false, Resume),
        (true, false, Refused("pending_actions")),
        (false, true, Refused("action_abi_digest_mismatch")),
        (true, true, Refused("action_abi_digest_mismatch")),
    ];
    for (wrong_output, wrong_abi, expected) in cases {
        check_pending_schedule(wrong_output, wrong_abi, expected)?;
    }
    Ok(())
}

fn check_pending_schedule(
    wrong_output: bool,
    wrong_abi: bool,
    expected: PendingOutcome,
) -> Result<(), Box<dyn std::error::Error>> {
    use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};
    let run = RunId::new(7_715);
    let action = ActionId::new(0);
    let ticket = pending_ticket(run, action);
    let workflow = action_then_finish_workflow()?;
    let contracts = [action_contract(action)?];
    let input = SlotValue::I64(0);
    let directory = tempfile::tempdir()?;
    let journal = open_journal(directory.path())?;
    let artifact =
        submit_artifact_with_contracts(&journal, &workflow, RuntimePolicy::Strict, &contracts)?;
    let abi = accepted_artifact_action_abi_digest(&artifact, action)?;
    let other = WorkflowDigest::from_bytes([0x72; 32]);
    ensure!(abi != other && abi.as_bytes() != [0; 32])?;
    let scheduled_abi = if wrong_abi { other } else { abi };
    append_current_admission(
        &journal,
        run,
        &workflow,
        &artifact,
        action_grants(action),
        RuntimePolicy::Strict,
        Box::from([(SlotIdx::ZERO, input)]),
    )?;
    let mut rows = pending_action_rows(run, ticket, scheduled_abi, input)?;
    if wrong_output {
        // Change the output independently of the scheduled ABI.
        let Some(JournalEvent::ActionScheduledTicket { input, output, .. }) = rows.last_mut()
        else {
            return Err("missing pending schedule".into());
        };
        ensure!(*input != *output)?;
        *output = *input;
    }
    append_events(&journal, rows.clone())?;
    drop(journal);
    let journal = open_journal(directory.path())?;
    let before = journal.events_for_run_full(run)?;
    ensure!(before.ends_with(&rows))?;
    let runtime = Runtime::new(
        shard_count(1)?,
        strict_config(),
        StorageRuntimeJournal::shared_strict(journal.clone()),
    )?;
    let boundary = runtime.pending_boundary_snapshot(8);
    let unchanged = || -> Result<(), Box<dyn std::error::Error>> {
        try_assert_eq!(runtime.pending_boundary_snapshot(8), boundary)?;
        try_assert_eq!(journal.events_for_run_full(run)?, before)?;
        ensure!(matches!(
            runtime.inspect_run_state(run),
            Err(RuntimeError::RunNotFound)
        ))?;
        ensure!(
            runtime
                .lookup_pending_action_ticket(run, u64::from(ticket.step.get()))
                .is_none()
        )?;
        Ok(())
    };
    let product = runtime.recover_product(run);
    if let PendingOutcome::Refused(reason) = expected {
        let refusal = RuntimeError::RecoveryCannotResume {
            reason: reason.into(),
        };
        try_assert_eq!(product, Err(refusal.clone()))?;
        unchanged()?;
        try_assert_eq!(runtime.recover_and_resume(run), Err(refusal))?;
    } else {
        let RuntimeRecoveryProduct::Resumable(live) = product? else {
            return Err("valid schedule refused".into());
        };
        try_assert_eq!(live.pending_action_ticket(), Some(ticket))?;
        unchanged()?;
        if matches!(expected, PendingOutcome::ReadOnly) {
            return Ok(());
        }
        runtime.recover_and_resume(run)?;
        try_assert_eq!(journal.events_for_run_full(run)?, before)?;
        let mut runtime = runtime;
        runtime.tick_all()?;
        try_assert_eq!(
            runtime.lookup_pending_action_ticket(run, u64::from(ticket.step.get())),
            Some(ticket)
        )?;
        try_assert_eq!(journal.events_for_run_full(run)?, before)?;
        return Ok(());
    }
    unchanged()
}
