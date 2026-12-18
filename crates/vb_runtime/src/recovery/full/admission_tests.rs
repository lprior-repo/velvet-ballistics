use super::*;
use crate::admission::RunAdmission;
use crate::journal::StorageRuntimeJournal;
use crate::runtime::Runtime;
use crate::shard::ShardConfig;
use std::num::NonZeroUsize;
use std::sync::Arc;
use vb_core::{
    AggregateResourceBudget, CompiledNodeKind, ResourceContract, SlotIdx, StepIdx, WorkflowParts,
};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn descriptor(value: u8) -> AggregateResourceBudget {
    AggregateResourceBudget {
        max_steps_executable: value.into(),
        max_action_tickets: value.into(),
        max_parallel_in_flight: value.into(),
        max_retries_per_action: value.into(),
        max_gather_pages: value.into(),
        max_gather_items: value.into(),
        max_for_each_iterations: value.into(),
        max_together_branches: value.into(),
        max_repeat_attempts: value.into(),
        max_run_time_seconds: value.into(),
        max_result_bytes: value.into(),
        max_total_slots_written: value.into(),
        max_timer_entries: value.into(),
        max_trace_events: value.into(),
        max_queue_depth: value.into(),
        max_journal_batch_bytes: value.into(),
        max_ipc_payload_bytes: value.into(),
        max_blob_bytes: value.into(),
        max_input_bytes: value.into(),
        max_step_budget_per_tick: value.into(),
        max_transitions_per_tick: value.into(),
        max_open_gates: value.into(),
        max_signal_subscriptions: value.into(),
        max_incident_emissions: value.into(),
        max_transitions: value.into(),
        max_journal_bytes_total: value.into(),
        max_value_store_entries: value.into(),
        max_cost_units: value.into(),
    }
}

#[test]
fn every_recorded_budget_dimension_is_enforced_without_mutation()
-> proptest::test_runner::TestCaseResult {
    let mut required = descriptor(2);
    required.max_run_time_seconds = 2_592_000;
    let mut enough = descriptor(3);
    enough.max_run_time_seconds = required.max_run_time_seconds;
    proptest::prop_assert_eq!(
        validate_recorded_budget_limits(&required, &required),
        Ok(())
    );
    proptest::prop_assert_eq!(validate_recorded_budget_limits(&enough, &required), Ok(()));
    let deficiencies: [(&str, fn(&mut AggregateResourceBudget)); 27] = [
        ("max_steps_executable", |budget| {
            budget.max_steps_executable = 1
        }),
        ("max_action_tickets", |budget| budget.max_action_tickets = 1),
        ("max_parallel_in_flight", |budget| {
            budget.max_parallel_in_flight = 1
        }),
        ("max_retries_per_action", |budget| {
            budget.max_retries_per_action = 1
        }),
        ("max_gather_pages", |budget| budget.max_gather_pages = 1),
        ("max_gather_items", |budget| budget.max_gather_items = 1),
        ("max_for_each_iterations", |budget| {
            budget.max_for_each_iterations = 1
        }),
        ("max_together_branches", |budget| {
            budget.max_together_branches = 1
        }),
        ("max_repeat_attempts", |budget| {
            budget.max_repeat_attempts = 1
        }),
        ("max_result_bytes", |budget| budget.max_result_bytes = 1),
        ("max_total_slots_written", |budget| {
            budget.max_total_slots_written = 1
        }),
        ("max_timer_entries", |budget| budget.max_timer_entries = 1),
        ("max_trace_events", |budget| budget.max_trace_events = 1),
        ("max_queue_depth", |budget| budget.max_queue_depth = 1),
        ("max_journal_batch_bytes", |budget| {
            budget.max_journal_batch_bytes = 1
        }),
        ("max_ipc_payload_bytes", |budget| {
            budget.max_ipc_payload_bytes = 1
        }),
        ("max_blob_bytes", |budget| budget.max_blob_bytes = 1),
        ("max_input_bytes", |budget| budget.max_input_bytes = 1),
        ("max_step_budget_per_tick", |budget| {
            budget.max_step_budget_per_tick = 1
        }),
        ("max_transitions_per_tick", |budget| {
            budget.max_transitions_per_tick = 1
        }),
        ("max_open_gates", |budget| budget.max_open_gates = 1),
        ("max_signal_subscriptions", |budget| {
            budget.max_signal_subscriptions = 1
        }),
        ("max_incident_emissions", |budget| {
            budget.max_incident_emissions = 1
        }),
        ("max_transitions", |budget| budget.max_transitions = 1),
        ("max_journal_bytes_total", |budget| {
            budget.max_journal_bytes_total = 1
        }),
        ("max_value_store_entries", |budget| {
            budget.max_value_store_entries = 1
        }),
        ("max_cost_units", |budget| budget.max_cost_units = 1),
    ];
    for (name, lower) in deficiencies {
        let mut recorded = enough;
        lower(&mut recorded);
        let before = postcard::to_allocvec(&recorded)?;
        proptest::prop_assert_eq!(
            validate_recorded_budget_limits(&recorded, &required),
            Err(cannot_resume_error("admission_budget_insufficient")),
            "{}",
            format_args!("{name}")
        );
        proptest::prop_assert_eq!(
            postcard::to_allocvec(&recorded)?,
            before,
            "{}",
            format_args!("{name}")
        );
    }
    Ok(())
}

#[test]
fn recorded_lifetime_is_a_positive_cap_not_a_minimum_reservation()
-> proptest::test_runner::TestCaseResult {
    let mut required = descriptor(2);
    required.max_run_time_seconds = 2_592_000;
    let mut recorded = descriptor(2);
    recorded.max_run_time_seconds = 3;
    proptest::prop_assert_eq!(
        validate_recorded_budget_limits(&recorded, &required),
        Ok(())
    );

    recorded.max_run_time_seconds = 0;
    proptest::prop_assert_eq!(
        validate_recorded_budget_limits(&recorded, &required),
        Err(cannot_resume_error("admission_budget_lifetime_invalid"))
    );
    recorded.max_run_time_seconds = required.max_run_time_seconds + 1;
    proptest::prop_assert_eq!(
        validate_recorded_budget_limits(&recorded, &required),
        Err(cannot_resume_error("admission_budget_lifetime_invalid"))
    );
    Ok(())
}

fn workflow() -> TestResult<CompiledWorkflow> {
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("recovered-budget-limits"),
        digest: WorkflowDigest::from_bytes([0; 32]),
        nodes: Box::from([
            vb_core::node(
                StepIdx::ZERO,
                CompiledNodeKind::Do {
                    action: ActionId::new(0),
                    input: SlotIdx::ZERO,
                },
                Some(SlotIdx::new(1)),
                Some(StepIdx::new(1)),
            ),
            vb_core::node(
                StepIdx::new(1),
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(1),
                },
                None,
                None,
            ),
        ]),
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
    };
    let workflow = CompiledWorkflow::try_from_parts(parts)?;
    let mut canonical_parts = workflow.to_parts();
    canonical_parts.digest = WorkflowDigest::from_bytes([0; 32]);
    let canonical = postcard::to_allocvec(&canonical_parts)?;
    canonical_parts.digest = WorkflowDigest::from_bytes(*blake3::hash(&canonical).as_bytes());
    Ok(CompiledWorkflow::try_from_parts(canonical_parts)?)
}

fn input_digest() -> TestResult<WorkflowDigest> {
    Ok(vb_storage::inputs::compute_input_digest(&[(
        SlotIdx::ZERO,
        vb_core::SlotValue::I64(7),
    )])?)
}

fn contract() -> TestResult<ActionContract> {
    Ok(ActionContract {
        id: ActionId::new(0),
        name: vb_core::action::ActionName::new("recovered-budget-action")?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 64,
        max_output_bytes: 64,
        timeout_ms: 1000,
        idempotency: vb_core::Idempotency::DeterministicPure,
        side_effect: vb_core::SideEffect::None,
        retry_safety: vb_core::RetrySafety::Safe,
        required_capabilities: Box::from([]),
    })
}

#[test]
fn current_requirements_validate_without_replacing_admission_identity_or_limits()
-> proptest::test_runner::TestCaseResult {
    let workflow = workflow()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let artifact = vb_storage::admission::prepare_compiled_artifact(
        &workflow,
        RuntimePolicy::Strict,
        &[contract()
            .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?],
    )?;
    let required = AggregateResourceBudget::from_workflow(&workflow)?;
    proptest::prop_assert_eq!(required.max_run_time_seconds, 2_592_000);
    let mut recorded = AggregateResourceBudget::from_workflow(&workflow)?;
    recorded.max_run_time_seconds = 3;
    let run = RunId::new(201);
    let admission = RunAdmission::with_budget(
        artifact.digest,
        run,
        CapabilitySet::empty(),
        RuntimePolicy::Strict,
        recorded,
    )
    .with_policy_pin(vb_storage::RunPolicyPin::Pinned(artifact.policy_digest))
    .with_input_digest(vb_storage::RunInputBinding::Digest(
        input_digest()
            .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?,
    ));
    let before = postcard::to_allocvec(&admission)?;
    validate_recovered_admission_evidence(RecoveredAdmissionEvidence {
        context: RecoveredAdmissionContext {
            run,
            expected_workflow: workflow.digest(),
            runtime_policy: RuntimePolicy::Strict,
        },
        admission: &admission,
        artifact: &artifact,
        workflow: &workflow,
    })?;
    proptest::prop_assert_eq!(admission.budget(), Some(recorded));
    proptest::prop_assert_eq!(postcard::to_allocvec(&admission)?, before);
    Ok(())
}

#[test]
fn missing_recorded_budget_fails_closed_without_mutation() -> proptest::test_runner::TestCaseResult
{
    let workflow = workflow()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let admission = RunAdmission::new(
        WorkflowDigest::from_bytes([8; 32]),
        RunId::new(202),
        CapabilitySet::empty(),
        RuntimePolicy::Strict,
    );
    let before = postcard::to_allocvec(&admission)?;
    proptest::prop_assert_eq!(
        validate_recovered_budget(&admission, &workflow),
        Err(cannot_resume_error("admission_budget_missing"))
    );
    proptest::prop_assert_eq!(admission.budget(), None);
    proptest::prop_assert_eq!(postcard::to_allocvec(&admission)?, before);
    Ok(())
}

#[test]
fn obsolete_admission_bytes_reject_while_current_journal_record_roundtrips()
-> proptest::test_runner::TestCaseResult {
    let admission_bytes = [
        0x2a, 0x2a, 0x2a, 0x2a, 0x2a, 0x2a, 0x2a, 0x2a, 0x2a, 0x2a, 0x2a, 0x2a, 0x2a, 0x2a, 0x2a,
        0x2a, 0x2a, 0x2a, 0x2a, 0x2a, 0x2a, 0x2a, 0x2a, 0x2a, 0x2a, 0x2a, 0x2a, 0x2a, 0x2a, 0x2a,
        0x2a, 0x2a, 0x92, 0x21, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    ];
    let obsolete_admission: Result<RunAdmission, _> = postcard::from_bytes(&admission_bytes);
    proptest::prop_assert_eq!(
        obsolete_admission,
        Err(postcard::Error::DeserializeUnexpectedEnd)
    );

    let event_bytes = hex_decode(concat!(
        "454a4256010018003c000000260000000000000000000000b18884489ad095c626e5884606c27aa4",
        "33591c671fca1b5f81680b7565ba60957cfdb313189221002a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2",
        "a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a0000"
    ))
    .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let (envelope, event) = vb_storage::codec::decode_journal_event(
        &event_bytes,
        vb_storage::constants::MAGIC_JOURNAL_EVENT,
        vb_storage::constants::MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    proptest::prop_assert!(
        matches!(event, vb_storage::JournalEvent::RunAdmission { .. }),
        "assertion failed: {}",
        stringify!(matches!(
            event,
            vb_storage::JournalEvent::RunAdmission { .. }
        ))
    );
    let digest_hex = blake3::hash(&event_bytes).to_hex();
    proptest::prop_assert_eq!(
        digest_hex.as_str(),
        "a459f12713fcd76acc67dc04d6717031a057bc55c5e29097c704cf5d14227fb7"
    );
    proptest::prop_assert_eq!(
        vb_storage::codec::encode_record(
            envelope.magic,
            event.record_kind(),
            envelope.sequence,
            &event,
            vb_storage::constants::MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?,
        event_bytes
    );
    Ok(())
}

fn hex_decode(value: &str) -> TestResult<Vec<u8>> {
    if !value.len().is_multiple_of(2) {
        return Err("hex fixture must contain pairs".into());
    }
    value
        .as_bytes()
        .chunks_exact(2)
        .map(|pair| {
            let pair = std::str::from_utf8(pair)?;
            Ok(u8::from_str_radix(pair, 16)?)
        })
        .collect()
}

struct DurableFixture {
    runtime: Runtime,
    journal: Arc<vb_storage::FjallJournal>,
    _dir: tempfile::TempDir,
    run: RunId,
    recorded: AggregateResourceBudget,
}

fn durable_fixture(
    deficient_cost: bool,
) -> Result<DurableFixture, proptest::test_runner::TestCaseError> {
    durable_fixture_with_lifetime(deficient_cost, Some(3), true)
}

fn durable_fixture_with_lifetime(
    deficient_cost: bool,
    lifetime: Option<u64>,
    include_origin: bool,
) -> Result<DurableFixture, proptest::test_runner::TestCaseError> {
    let dir = tempfile::tempdir()?;
    let journal = Arc::new(vb_storage::FjallJournal::open(dir.path(), None)?);
    let workflow = workflow()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let contract = contract()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let artifact = vb_storage::submit_artifact_with_contracts(
        &journal,
        &workflow,
        RuntimePolicy::Strict,
        std::slice::from_ref(&contract),
    )?;
    let artifact_digest = artifact.digest;
    let policy_digest = artifact.policy_digest;
    let run = RunId::new(203);
    let source = b"recovered budget workflow source".to_vec();
    let source_digest = WorkflowDigest::from_bytes(*blake3::hash(&source).as_bytes());
    let inputs = vb_storage::RunInputsRecord::new(
        run,
        artifact_digest,
        source_digest,
        &workflow,
        Box::from([(SlotIdx::ZERO, vb_core::SlotValue::I64(7))]),
    )
    .map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!(
            "create retained input fixture: {error}"
        ))
    })?;
    let input_digest = inputs.input_digest();
    let accepted_at_ms = crate::shard::helpers::wall_clock_millis_since_epoch()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("clock unavailable"))?;
    let current_control = !deficient_cost && lifetime == Some(3) && include_origin;
    if current_control {
        let submission = vb_storage::RunSubmission::new(
            vb_storage::WorkflowSourceRecord {
                digest: source_digest,
                source,
            },
            artifact.clone(),
            inputs.clone(),
            vb_storage::RunHeaderRecord {
                run,
                workflow_id: vb_core::WorkflowId::new(0),
                compiled_digest: workflow.digest(),
                status: 0,
                accepted_at_ms,
            },
        )?;
        journal.commit_run_submission(&submission, RuntimePolicy::Strict)?;
    }
    let mut recorded = AggregateResourceBudget::from_workflow(&workflow)?;
    if !current_control {
        if let Some(seconds) = lifetime {
            recorded.max_run_time_seconds = seconds;
        }
        if deficient_cost {
            recorded.max_cost_units = recorded.max_cost_units.checked_sub(1).ok_or_else(|| {
                proptest::test_runner::TestCaseError::fail("positive action cost required")
            })?;
        } else {
            recorded.max_cost_units = recorded.max_cost_units.checked_add(1).ok_or_else(|| {
                proptest::test_runner::TestCaseError::fail(
                    "larger recorded cost must remain bounded",
                )
            })?;
            if lifetime.is_none_or(|seconds| {
                seconds > 0
                    && seconds <= vb_core::BoundednessPolicy::DEFAULT.absolute_max_run_time_seconds
            }) {
                validate_descriptor(&recorded).map_err(|error| {
                    proptest::test_runner::TestCaseError::fail(error.to_string())
                })?;
            }
        }
    }
    let seq = vb_core::SeqNo::new(2);
    let ticket = vb_core::ActionTicket {
        run,
        step: StepIdx::ZERO,
        seq,
        action: ActionId::new(0),
        run_attempt: 1,
        attempt: 1,
        capacity: 1,
        idempotency_key: vb_core::action::compute_action_idempotency_key(
            run,
            1,
            seq,
            ActionId::new(0),
        ),
        fencing_token: 0,
    };
    let mut events = Vec::new();
    if !current_control {
        events.push(vb_storage::JournalEvent::RunAccepted {
            run,
            seq: vb_storage::EventSeq::ZERO,
            workflow: workflow.digest(),
        });
        events.push(match lifetime {
            Some(_) => vb_storage::JournalEvent::RunAdmissionBudget {
                run,
                seq: vb_storage::EventSeq::new(1),
                artifact_digest,
                input_digest: vb_storage::RunInputBinding::Digest(input_digest),
                policy_pin: vb_storage::RunPolicyPin::Pinned(policy_digest),
                granted_capabilities: CapabilitySet::empty(),
                policy: RuntimePolicy::Strict,
                budget: recorded,
            },
            None => vb_storage::JournalEvent::RunAdmission {
                run,
                seq: vb_storage::EventSeq::new(1),
                artifact_digest,
                input_digest: vb_storage::RunInputBinding::Digest(input_digest),
                policy_pin: vb_storage::RunPolicyPin::Pinned(policy_digest),
                granted_capabilities: CapabilitySet::empty(),
                policy: RuntimePolicy::Strict,
            },
        });
    }
    let has_origin = include_origin && lifetime.is_some();
    if has_origin && !current_control {
        events.push(vb_storage::JournalEvent::CompatibilityDecisionEvent {
            run,
            seq: vb_storage::EventSeq::new(2),
            decision: vb_storage::compat::decide_boundary(
                vb_storage::compat::artifact_ir_version_inputs(artifact.artifact_version),
                vb_storage::compat::schema_version_digest(artifact.artifact_version),
                vb_storage::compat::schema_version_digest(vb_storage::compat::CURRENT_IR_VERSION),
            ),
        });
        events.push(vb_storage::JournalEvent::RunBudgetOriginEvent {
            run,
            seq: vb_storage::EventSeq::new(3),
            started_millis: accepted_at_ms,
        });
    }
    let step_seq: u64 = if current_control || has_origin { 4 } else { 2 };
    let action_event_seq = step_seq
        .checked_add(1)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("action seq overflow"))?;
    events.extend([
        vb_storage::JournalEvent::StepStarted {
            run,
            seq: vb_storage::EventSeq::new(step_seq),
            step: StepIdx::ZERO,
            attempt: 1,
        },
        vb_storage::JournalEvent::ActionScheduledTicket {
            run,
            seq: vb_storage::EventSeq::new(action_event_seq),
            ticket,
            input: SlotIdx::ZERO,
            output: SlotIdx::new(1),
            action_abi_digest: action_contract_abi_digest(&contract)?,
        },
    ]);
    if !current_control {
        if has_origin {
            journal.append_runtime_admission_batch(
                &events[..4],
                &inputs,
                vb_storage::DurabilityProfile::Strict,
            )?;
            for event in events.iter().skip(4) {
                journal.append_strict(event)?;
            }
        } else {
            for event in events {
                journal.append_strict(&event)?;
            }
        }
    }
    let runtime = Runtime::new(
        NonZeroUsize::MIN,
        ShardConfig {
            policy: RuntimePolicy::Strict,
            ..ShardConfig::default()
        },
        StorageRuntimeJournal::shared_strict(Arc::clone(&journal)),
    )?;
    Ok(DurableFixture {
        runtime,
        journal,
        _dir: dir,
        run,
        recorded,
    })
}

#[test]
fn sufficient_budget_recovery_query_is_a_nonmutating_artifact_control()
-> proptest::test_runner::TestCaseResult {
    let fixture = durable_fixture(false)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let before = fixture.journal.events_for_run_full(fixture.run)?;
    let admission_seq = before
        .iter()
        .find_map(|event| match event {
            vb_storage::JournalEvent::RunAdmissionBudget { seq, .. } => Some(*seq),
            _ => None,
        })
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("persisted budgeted admission missing")
        })?;
    let admission_wire = fixture
        .journal
        .get_event_bytes(fixture.run, admission_seq)?
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("persisted budgeted admission bytes missing")
        })?;
    let state = fixture.runtime.pending_boundary_snapshot(4);
    let required = AggregateResourceBudget::from_workflow(
        &workflow()
            .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?,
    )?;
    proptest::prop_assert_eq!(required.max_run_time_seconds, 2_592_000);
    proptest::prop_assert_eq!(
        fixture.recorded.max_run_time_seconds,
        required.max_run_time_seconds
    );
    proptest::prop_assert_eq!(fixture.recorded.max_cost_units, required.max_cost_units);
    let original =
        crate::recovery::hydrate_run_admission_from_events(&before).ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("original durable admission missing")
        })?;
    proptest::prop_assert_eq!(original.budget(), Some(fixture.recorded));
    let original_bytes = postcard::to_allocvec(&original)?;
    let product = match fixture.runtime.recover_product(fixture.run)? {
        crate::recovery::RuntimeRecoveryProduct::Resumable(product) => product,
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected artifact recovery control, got {other:?}"
            )));
        }
    };
    let command = product.into_recover_command();
    let carried = match &command.admission {
        crate::shard::types::RecoveredAdmissionKind::Historical(admission) => admission,
        _ => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "recovery command lost historical admission",
            ));
        }
    };
    proptest::prop_assert_eq!(carried.as_ref(), &original);
    proptest::prop_assert_eq!(carried.budget(), Some(fixture.recorded));
    proptest::prop_assert_eq!(carried.budget(), Some(required));
    proptest::prop_assert_eq!(postcard::to_allocvec(carried.as_ref())?, original_bytes);
    proptest::prop_assert_eq!(command.run, fixture.run);
    proptest::prop_assert_eq!(command.artifact_digest, original.artifact_digest());
    proptest::prop_assert_eq!(fixture.runtime.pending_boundary_snapshot(4), state);
    proptest::prop_assert_eq!(fixture.journal.events_for_run_full(fixture.run)?, before);
    proptest::prop_assert_eq!(
        fixture
            .journal
            .get_event_bytes(fixture.run, admission_seq)?,
        Some(admission_wire)
    );
    Ok(())
}

#[test]
fn underfunded_cost_refuses_public_recovery_before_enqueue_or_state_mutation()
-> proptest::test_runner::TestCaseResult {
    let fixture = durable_fixture(true)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let before = fixture.journal.events_for_run_full(fixture.run)?;
    let state = fixture.runtime.pending_boundary_snapshot(4);
    let error = cannot_resume_error("admission_budget_insufficient");
    proptest::prop_assert_eq!(
        fixture.runtime.recover_product(fixture.run),
        Err(error.clone())
    );
    proptest::prop_assert_eq!(fixture.runtime.recover_and_resume(fixture.run), Err(error));
    proptest::prop_assert_eq!(fixture.runtime.pending_boundary_snapshot(4), state);
    proptest::prop_assert_eq!(fixture.journal.events_for_run_full(fixture.run)?, before);
    proptest::prop_assert!(
        matches!(
            fixture.runtime.snapshot_run(fixture.run, 1)?,
            crate::shard::InspectResponse::NotFound { .. }
        ),
        "assertion failed: {}",
        stringify!(matches!(
            fixture.runtime.snapshot_run(fixture.run, 1)?,
            crate::shard::InspectResponse::NotFound { .. }
        ))
    );
    proptest::prop_assert!(fixture.journal.events_for_run_full(fixture.run)?.iter().any(|event| matches!(event,
        vb_storage::JournalEvent::RunAdmissionBudget { budget, .. } if *budget == fixture.recorded)), "assertion failed: {}", stringify!(fixture.journal.events_for_run_full(fixture.run)?.iter().any(|event| matches!(event,
        vb_storage::JournalEvent::RunAdmissionBudget { budget, .. } if *budget == fixture.recorded))));
    Ok(())
}

#[test]
fn persisted_invalid_lifetime_headers_refuse_public_recovery_without_mutation()
-> proptest::test_runner::TestCaseResult {
    let ceiling = vb_core::BoundednessPolicy::DEFAULT.absolute_max_run_time_seconds;
    for (lifetime, reason) in [
        (None, "admission_missing"),
        (Some(0), "admission_budget_lifetime_invalid"),
        (
            Some(ceiling.checked_add(1).ok_or_else(|| {
                proptest::test_runner::TestCaseError::fail("profile ceiling overflow")
            })?),
            "admission_budget_lifetime_invalid",
        ),
    ] {
        let fixture = durable_fixture_with_lifetime(false, lifetime, true)?;
        let before = fixture.journal.events_for_run_full(fixture.run)?;
        let pending = fixture.runtime.pending_boundary_snapshot(4);
        proptest::prop_assert_eq!(
            fixture.runtime.recover_product(fixture.run),
            Err(cannot_resume_error(reason))
        );
        proptest::prop_assert_eq!(fixture.runtime.pending_boundary_snapshot(4), pending);
        proptest::prop_assert_eq!(fixture.journal.events_for_run_full(fixture.run)?, before);
        proptest::prop_assert!(
            matches!(
                fixture.runtime.snapshot_run(fixture.run, 1)?,
                crate::shard::InspectResponse::NotFound { .. }
            ),
            "assertion failed: {}",
            stringify!(matches!(
                fixture.runtime.snapshot_run(fixture.run, 1)?,
                crate::shard::InspectResponse::NotFound { .. }
            ))
        );
    }
    Ok(())
}

fn validate_descriptor(budget: &AggregateResourceBudget) -> TestResult {
    vb_core::budget::validate_aggregate_budget(budget, &vb_core::BoundednessPolicy::DEFAULT)?;
    vb_core::budget::validate_step_ceilings(budget)?;
    Ok(())
}

#[test]
fn one_hot_required_dimensions_bind_their_own_recorded_limits()
-> proptest::test_runner::TestCaseResult {
    let raise: [(&str, fn(&mut AggregateResourceBudget)); 27] = [
        ("max_steps_executable", |required| {
            required.max_steps_executable = 3
        }),
        ("max_action_tickets", |required| {
            required.max_action_tickets = 3
        }),
        ("max_parallel_in_flight", |required| {
            required.max_parallel_in_flight = 3
        }),
        ("max_retries_per_action", |required| {
            required.max_retries_per_action = 3
        }),
        ("max_gather_pages", |required| required.max_gather_pages = 3),
        ("max_gather_items", |required| required.max_gather_items = 3),
        ("max_for_each_iterations", |required| {
            required.max_for_each_iterations = 3
        }),
        ("max_together_branches", |required| {
            required.max_together_branches = 3
        }),
        ("max_repeat_attempts", |required| {
            required.max_repeat_attempts = 3
        }),
        ("max_result_bytes", |required| required.max_result_bytes = 3),
        ("max_total_slots_written", |required| {
            required.max_total_slots_written = 3
        }),
        ("max_timer_entries", |required| {
            required.max_timer_entries = 3
        }),
        ("max_trace_events", |required| required.max_trace_events = 3),
        ("max_queue_depth", |required| required.max_queue_depth = 3),
        ("max_journal_batch_bytes", |required| {
            required.max_journal_batch_bytes = 3
        }),
        ("max_ipc_payload_bytes", |required| {
            required.max_ipc_payload_bytes = 3
        }),
        ("max_blob_bytes", |required| required.max_blob_bytes = 3),
        ("max_input_bytes", |required| required.max_input_bytes = 3),
        ("max_step_budget_per_tick", |required| {
            required.max_step_budget_per_tick = 3
        }),
        ("max_transitions_per_tick", |required| {
            required.max_transitions_per_tick = 3
        }),
        ("max_open_gates", |required| required.max_open_gates = 3),
        ("max_signal_subscriptions", |required| {
            required.max_signal_subscriptions = 3
        }),
        ("max_incident_emissions", |required| {
            required.max_incident_emissions = 3
        }),
        ("max_transitions", |required| required.max_transitions = 3),
        ("max_journal_bytes_total", |required| {
            required.max_journal_bytes_total = 3
        }),
        ("max_value_store_entries", |required| {
            required.max_value_store_entries = 3
        }),
        ("max_cost_units", |required| required.max_cost_units = 3),
    ];
    let mut uniform_two = descriptor(2);
    uniform_two.max_run_time_seconds = 1;
    let mut larger = descriptor(3);
    larger.max_run_time_seconds = 1;
    validate_descriptor(&uniform_two)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    validate_descriptor(&larger)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    for (name, raise) in raise {
        let mut required = descriptor(1);
        required.max_run_time_seconds = 1;
        raise(&mut required);
        validate_descriptor(&required)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
        let exact = required;
        proptest::prop_assert_eq!(
            validate_recorded_budget_limits(&exact, &required),
            Ok(()),
            "{}",
            format_args!("{name}: sufficient exact control")
        );
        proptest::prop_assert_eq!(
            validate_recorded_budget_limits(&larger, &required),
            Ok(()),
            "{}",
            format_args!("{name}: sufficient larger control")
        );
        let before = postcard::to_allocvec(&uniform_two)?;
        proptest::prop_assert_eq!(
            validate_recorded_budget_limits(&uniform_two, &required),
            Err(cannot_resume_error("admission_budget_insufficient")),
            "{}",
            format_args!("{name}: only the elevated required dimension exceeds recorded limits")
        );
        proptest::prop_assert_eq!(
            postcard::to_allocvec(&uniform_two)?,
            before,
            "{}",
            format_args!("{name}")
        );
    }
    Ok(())
}

#[test]
fn recovery_product_carries_reconstructed_open_gate_into_command()
-> proptest::test_runner::TestCaseResult {
    let fixture = durable_fixture(false)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let gate = vb_core::manual_gate::ManualGate {
        id: vb_core::manual_gate::GateId::new(7),
        run: fixture.run,
        action: ActionId::new(9),
        risk: vb_core::manual_gate::RiskClass::High,
        compensatable: false,
        required_role: vb_core::manual_gate::ApproverRole::new("deploy-approver".to_string())
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("gate role must be valid"))?,
        separation_of_duties: vb_core::manual_gate::SeparationOfDuties::DistinctFromRequester,
        evidence_bundle_digest: vb_core::manual_gate::GateDigest::from_bytes([1u8; 32]),
        prompt_digest: vb_core::manual_gate::GateDigest::from_bytes([2u8; 32]),
        timeout_ms: 1_000,
        escalation_policy_digest: vb_core::manual_gate::GateDigest::from_bytes([3u8; 32]),
        break_glass_allowed: true,
        approval_reason_required: true,
    };
    let requester = vb_core::manual_gate::ApproverId::new("bob".to_string())
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("requester must be valid"))?;
    let next_sequence = fixture
        .journal
        .events_for_run_full(fixture.run)?
        .last()
        .map(vb_storage::JournalEvent::seq)
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("current fixture event tail must be present")
        })?
        .get()
        .checked_add(1)
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("open gate event sequence overflow")
        })?;
    let opened = crate::manual_gate::gate_opened_event(
        gate.clone(),
        0,
        requester.clone(),
        vb_storage::EventSeq::new(next_sequence),
    );
    fixture.journal.append_strict(&opened)?;
    let product = match fixture.runtime.recover_product(fixture.run)? {
        crate::recovery::RuntimeRecoveryProduct::Resumable(product) => product,
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected resumable recovery product, got {other:?}"
            )));
        }
    };
    let command = product.into_recover_command();
    proptest::prop_assert_eq!(
        command.open_gates.len(),
        1,
        "recovery command must carry exactly one reconstructed open gate"
    );
    let open = &command.open_gates[0];
    proptest::prop_assert_eq!(
        &open.gate,
        &gate,
        "carried gate must match the journaled gate"
    );
    proptest::prop_assert_eq!(
        open.opened_at_ms,
        0,
        "carried gate must keep its opening time"
    );
    proptest::prop_assert_eq!(
        &open.requester,
        &requester,
        "carried gate must keep its requester"
    );
    proptest::prop_assert_eq!(
        &open.delegated_to,
        &None,
        "freshly opened gate has no delegate"
    );
    Ok(())
}

#[test]
fn recovered_capabilities_reject_extra_cap_when_required_capabilities_has_duplicates()
-> proptest::test_runner::TestCaseResult {
    let workflow = workflow()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let required = vb_core::Capability::new("network".into(), ActionId::new(0));
    let extra = vb_core::Capability::new("secrets".into(), ActionId::new(2));
    let mut action_contract = contract()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    action_contract.required_capabilities = Box::from([required.clone()]);
    let mut artifact = vb_storage::admission::prepare_compiled_artifact(
        &workflow,
        RuntimePolicy::Strict,
        &[action_contract],
    )?;
    artifact.required_capabilities = Box::from([required.clone(), required.clone()]);
    let recorded = AggregateResourceBudget::from_workflow(&workflow)?;
    let run = RunId::new(209);
    let smuggled = RunAdmission::with_budget(
        artifact.digest,
        run,
        CapabilitySet::from_grants(Box::from([required.clone(), extra])),
        RuntimePolicy::Strict,
        recorded,
    )
    .with_policy_pin(vb_storage::RunPolicyPin::Pinned(artifact.policy_digest))
    .with_input_digest(vb_storage::RunInputBinding::Digest(
        input_digest()
            .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?,
    ));

    let err = validate_recovered_admission_evidence(RecoveredAdmissionEvidence {
        context: RecoveredAdmissionContext {
            run,
            expected_workflow: workflow.digest(),
            runtime_policy: RuntimePolicy::Strict,
        },
        admission: &smuggled,
        artifact: &artifact,
        workflow: &workflow,
    });
    proptest::prop_assert_eq!(
        err,
        Err(RuntimeError::RecoveryCannotResume {
            reason: String::from("admission_capabilities_mismatch"),
        })
    );

    let exact = RunAdmission::with_budget(
        artifact.digest,
        run,
        CapabilitySet::from_grants(Box::from([required])),
        RuntimePolicy::Strict,
        recorded,
    )
    .with_policy_pin(vb_storage::RunPolicyPin::Pinned(artifact.policy_digest))
    .with_input_digest(vb_storage::RunInputBinding::Digest(
        input_digest()
            .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?,
    ));
    validate_recovered_admission_evidence(RecoveredAdmissionEvidence {
        context: RecoveredAdmissionContext {
            run,
            expected_workflow: workflow.digest(),
            runtime_policy: RuntimePolicy::Strict,
        },
        admission: &exact,
        artifact: &artifact,
        workflow: &workflow,
    })?;
    Ok(())
}

#[cfg(test)]
#[path = "admission_tests/concurrent_lifetime.rs"]
mod concurrent_lifetime;

#[path = "admission_tests/identity.rs"]
mod identity_cases;
