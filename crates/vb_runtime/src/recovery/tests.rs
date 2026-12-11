use super::{
    DurableFrameRecoveryBoundary, RecoveryResumeStatus, RuntimeRecoveryBoundary,
    SummaryRecoveryBoundary,
};
use crate::RuntimeError;
use crate::recovery::recovery_boundary_from_hydration;
use vb_core::{ActionId, RunId, SlotIdx, SlotValue, StepIdx, Taint, WorkflowDigest};
use vb_storage::EventSeq;
use vb_storage::recovery::{
    RecoveredPendingAction, RecoveredSlotEntry, RecoveredStepEntry, RecoveredStepState,
    RecoveryCannotResumeState, RecoveryFrameSeed, RecoveryHydration, RecoveryRuntimeSummary,
    RecoveryTerminalState, UnsupportedRecoveryState,
};

fn admission_budget() -> vb_core::AggregateResourceBudget {
    vb_core::AggregateResourceBudget {
        max_steps_executable: 1,
        max_action_tickets: 1,
        max_parallel_in_flight: 1,
        max_retries_per_action: 1,
        max_gather_pages: 1,
        max_gather_items: 1,
        max_for_each_iterations: 1,
        max_together_branches: 1,
        max_repeat_attempts: 1,
        max_run_time_seconds: 1,
        max_result_bytes: 1,
        max_total_slots_written: 1,
        max_timer_entries: 1,
        max_trace_events: 1,
        max_queue_depth: 1,
        max_journal_batch_bytes: 1,
        max_ipc_payload_bytes: 1,
        max_blob_bytes: 1,
        max_input_bytes: 1,
        max_step_budget_per_tick: 1,
        max_transitions_per_tick: 1,
        max_open_gates: 1,
        max_signal_subscriptions: 1,
        max_incident_emissions: 1,
        max_transitions: 1,
        max_journal_bytes_total: 1,
        max_value_store_entries: 1,
        max_cost_units: 1,
    }
}

fn budgeted_admission_event(run: RunId) -> vb_storage::JournalEvent {
    vb_storage::JournalEvent::RunAdmissionBudget {
        run,
        seq: EventSeq::new(1),
        artifact_digest: WorkflowDigest::from_bytes([0x31; 32]),
        input_digest: vb_storage::RunInputBinding::Digest(WorkflowDigest::from_bytes([0x32; 32])),
        policy_pin: vb_storage::RunPolicyPin::Pinned(WorkflowDigest::from_bytes([0x33; 32])),
        granted_capabilities: vb_core::CapabilitySet::empty(),
        policy: vb_core::RuntimePolicy::Strict,
        budget: admission_budget(),
    }
}

#[test]
fn current_admission_hydration_keeps_budget_and_bindings_from_one_receipt() {
    let run = RunId::new(31_001);
    let events = [budgeted_admission_event(run)];

    let expected = crate::admission::RunAdmission::with_budget(
        WorkflowDigest::from_bytes([0x31; 32]),
        run,
        vb_core::CapabilitySet::empty(),
        vb_core::RuntimePolicy::Strict,
        admission_budget(),
    )
    .with_policy_pin(vb_storage::RunPolicyPin::Pinned(
        WorkflowDigest::from_bytes([0x33; 32]),
    ))
    .with_input_digest(vb_storage::RunInputBinding::Digest(
        WorkflowDigest::from_bytes([0x32; 32]),
    ));
    assert_eq!(
        super::hydrate_run_admission_from_events(&events),
        Some(expected)
    );
}

#[test]
fn current_admission_hydration_keeps_budget_and_bindings_after_fjall_reopen()
-> Result<(), Box<dyn std::error::Error>> {
    let run = RunId::new(31_004);
    let event = budgeted_admission_event(run);
    let accepted = vb_storage::JournalEvent::RunAccepted {
        run,
        seq: EventSeq::ZERO,
        workflow: WorkflowDigest::from_bytes([0x35; 32]),
    };
    let directory = tempfile::tempdir()?;
    {
        let journal = vb_storage::FjallJournal::open(directory.path(), None)?;
        journal.append_strict(&accepted)?;
        journal.append_strict(&event)?;
    }
    let journal = vb_storage::FjallJournal::open(directory.path(), None)?;
    let events = journal.events_for_run_full(run)?;
    assert_eq!(events, vec![accepted, event]);
    let expected = crate::admission::RunAdmission::with_budget(
        WorkflowDigest::from_bytes([0x31; 32]),
        run,
        vb_core::CapabilitySet::empty(),
        vb_core::RuntimePolicy::Strict,
        admission_budget(),
    )
    .with_policy_pin(vb_storage::RunPolicyPin::Pinned(
        WorkflowDigest::from_bytes([0x33; 32]),
    ))
    .with_input_digest(vb_storage::RunInputBinding::Digest(
        WorkflowDigest::from_bytes([0x32; 32]),
    ));
    assert_eq!(
        super::hydrate_run_admission_from_events(&events),
        Some(expected)
    );
    Ok(())
}

#[test]
fn current_admission_hydration_rejects_legacy_and_ambiguous_receipts() {
    let run = RunId::new(31_002);
    let legacy = vb_storage::JournalEvent::RunAdmission {
        run,
        seq: EventSeq::new(1),
        artifact_digest: WorkflowDigest::from_bytes([0x31; 32]),
        input_digest: vb_storage::RunInputBinding::Digest(WorkflowDigest::from_bytes([0x32; 32])),
        policy_pin: vb_storage::RunPolicyPin::Pinned(WorkflowDigest::from_bytes([0x33; 32])),
        granted_capabilities: vb_core::CapabilitySet::empty(),
        policy: vb_core::RuntimePolicy::Strict,
    };
    assert_eq!(super::hydrate_run_admission_from_events(&[legacy]), None);

    let mut unbound = budgeted_admission_event(run);
    if let vb_storage::JournalEvent::RunAdmissionBudget { input_digest, .. } = &mut unbound {
        *input_digest = vb_storage::RunInputBinding::LegacyUnbound;
    }
    assert_eq!(super::hydrate_run_admission_from_events(&[unbound]), None);

    let mut unverified = budgeted_admission_event(run);
    if let vb_storage::JournalEvent::RunAdmissionBudget { policy_pin, .. } = &mut unverified {
        *policy_pin = vb_storage::RunPolicyPin::Unverified;
    }
    assert_eq!(
        super::hydrate_run_admission_from_events(&[unverified]),
        None
    );

    let current = budgeted_admission_event(run);
    assert_eq!(
        super::hydrate_run_admission_from_events(&[current.clone(), current]),
        None
    );
}

#[test]
fn current_admission_validation_rejects_unbudgeted_unbound_and_unpinned_state() {
    let run = RunId::new(31_003);
    let digest = WorkflowDigest::from_bytes([0x34; 32]);
    let unbudgeted = crate::admission::RunAdmission::new(
        digest,
        run,
        vb_core::CapabilitySet::empty(),
        vb_core::RuntimePolicy::Strict,
    );
    assert_eq!(
        super::validate_current_admission(&unbudgeted),
        Err(RuntimeError::RecoveryCannotResume {
            reason: String::from("admission_budget_missing")
        })
    );

    let unbound = crate::admission::RunAdmission::with_budget(
        digest,
        run,
        vb_core::CapabilitySet::empty(),
        vb_core::RuntimePolicy::Strict,
        admission_budget(),
    );
    assert_eq!(
        super::validate_current_admission(&unbound),
        Err(RuntimeError::RecoveryCannotResume {
            reason: String::from("admission_input_binding_missing")
        })
    );

    let unpinned = unbound.with_input_digest(vb_storage::RunInputBinding::Digest(digest));
    assert_eq!(
        super::validate_current_admission(&unpinned),
        Err(RuntimeError::RecoveryCannotResume {
            reason: String::from("admission_policy_pin_missing")
        })
    );
}

fn shape_validation_seed() -> RecoveryFrameSeed {
    RecoveryFrameSeed {
        summary: RecoveryRuntimeSummary {
            run: RunId::new(26000),
            first_seq: EventSeq::new(0),
            last_seq: EventSeq::new(1),
            workflow: Some(WorkflowDigest::from_bytes([0x26; 32])),
            steps_started: 1,
            steps_succeeded: 0,
            actions_scheduled: 0,
            actions_resolved: 0,
            suspensions: 0,
            slots_written: 1,
            terminal: None,
        },
        first_step: StepIdx::ZERO,
        step_count: 2,
        slot_count: 2,
        pc: StepIdx::ZERO,
        steps: vec![RecoveredStepEntry {
            step: StepIdx::ZERO,
            state: RecoveredStepState::Running,
        }],
        slots: vec![RecoveredSlotEntry {
            slot: SlotIdx::ZERO,
            value: SlotValue::I64(1),
            taint: Taint::Clean,
        }],
        pending_actions: Vec::new(),
        unsupported: UnsupportedRecoveryState::SUPPORTED,
    }
}

fn assert_invalid_seed_shape(seed: RecoveryFrameSeed) {
    let boundary = DurableFrameRecoveryBoundary::from_seed(seed);
    assert_eq!(
        boundary.hydrate_run_frame(),
        Err(RuntimeError::InvalidRecoveryHydration)
    );
}

fn recovered_slot(slot: SlotIdx, value: i64) -> RecoveredSlotEntry {
    RecoveredSlotEntry {
        slot,
        value: SlotValue::I64(value),
        taint: Taint::Clean,
    }
}

fn recovered_pending_action(step: StepIdx, action: u16) -> RecoveredPendingAction {
    RecoveredPendingAction {
        step,
        action: ActionId::new(action),
    }
}

#[test]
fn summary_recovery_boundary_exposes_summary() {
    let summary = RecoveryRuntimeSummary {
        run: RunId::new(15),
        first_seq: EventSeq::new(0),
        last_seq: EventSeq::new(2),
        workflow: Some(WorkflowDigest::from_bytes([4; 32])),
        steps_started: 1,
        steps_succeeded: 2,
        actions_scheduled: 0,
        actions_resolved: 0,
        suspensions: 0,
        slots_written: 1,
        terminal: Some(RecoveryTerminalState::Finished {
            result: SlotIdx::new(2),
        }),
    };
    let boundary = SummaryRecoveryBoundary::from_summary(summary);

    assert_eq!(boundary.summary(), summary);
}

#[test]
fn summary_recovery_boundary_rejects_full_frame_hydration() {
    let summary = RecoveryRuntimeSummary {
        run: RunId::new(16),
        first_seq: EventSeq::new(0),
        last_seq: EventSeq::new(0),
        workflow: None,
        steps_started: 0,
        steps_succeeded: 0,
        actions_scheduled: 0,
        actions_resolved: 0,
        suspensions: 0,
        slots_written: 0,
        terminal: None,
    };
    let boundary = SummaryRecoveryBoundary::from_summary(summary);

    assert_eq!(
        boundary.hydrate_run_frame(),
        Err(RuntimeError::UnsupportedFullRecoveryHydration)
    );
}

#[test]
fn durable_frame_recovery_boundary_rejects_frame_only_minimal_state() {
    let run = RunId::new(17);
    let summary = RecoveryRuntimeSummary {
        run,
        first_seq: EventSeq::new(0),
        last_seq: EventSeq::new(3),
        workflow: Some(WorkflowDigest::from_bytes([5; 32])),
        steps_started: 2,
        steps_succeeded: 1,
        actions_scheduled: 0,
        actions_resolved: 0,
        suspensions: 1,
        slots_written: 0,
        terminal: None,
    };
    let seed = RecoveryFrameSeed {
        summary,
        first_step: StepIdx::ZERO,
        step_count: 4,
        slot_count: 0,
        pc: StepIdx::new(3),
        steps: vec![
            RecoveredStepEntry {
                step: StepIdx::new(1),
                state: RecoveredStepState::Waiting,
            },
            RecoveredStepEntry {
                step: StepIdx::new(3),
                state: RecoveredStepState::Succeeded,
            },
        ],
        slots: Vec::new(),
        pending_actions: Vec::new(),
        unsupported: UnsupportedRecoveryState {
            slot_values: false,
            slot_taint: false,
            action_payloads: false,
            pending_actions: false,
        },
    };
    let boundary = DurableFrameRecoveryBoundary::from_seed(seed);

    let cannot_resume = RecoveryCannotResumeState {
        pending_timers: true,
        workflow_missing: true,
        store_missing: true,
        action_attempts_missing: true,
        admission_missing: true,
        collect_states_missing: true,
        action_contracts_missing: true,
        action_abi_digests_missing: true,
        ..RecoveryCannotResumeState::RESUMABLE
    };
    assert_eq!(boundary.cannot_resume_state(), cannot_resume);
    assert_eq!(
        boundary.resume_status(),
        RecoveryResumeStatus::CannotResume(cannot_resume)
    );
    assert_eq!(
        boundary.hydrate_run_frame(),
        Err(RuntimeError::RecoveryCannotResume {
            reason: String::from("pending_timers")
        })
    );
    assert_eq!(
        boundary.unsupported_state(),
        UnsupportedRecoveryState {
            slot_values: false,
            slot_taint: false,
            action_payloads: false,
            pending_actions: false,
        }
    );
}

#[test]
fn durable_frame_recovery_boundary_rejects_inconsistent_seed() {
    let summary = RecoveryRuntimeSummary {
        run: RunId::new(18),
        first_seq: EventSeq::new(0),
        last_seq: EventSeq::new(1),
        workflow: None,
        steps_started: 1,
        steps_succeeded: 0,
        actions_scheduled: 0,
        actions_resolved: 0,
        suspensions: 0,
        slots_written: 0,
        terminal: None,
    };
    let seed = RecoveryFrameSeed {
        summary,
        first_step: StepIdx::ZERO,
        step_count: 1,
        slot_count: 0,
        pc: StepIdx::ZERO,
        steps: vec![RecoveredStepEntry {
            step: StepIdx::new(2),
            state: RecoveredStepState::Running,
        }],
        slots: Vec::new(),
        pending_actions: Vec::new(),
        unsupported: UnsupportedRecoveryState {
            slot_values: false,
            slot_taint: false,
            action_payloads: false,
            pending_actions: false,
        },
    };
    let boundary = DurableFrameRecoveryBoundary::from_seed(seed);

    assert_eq!(
        boundary.hydrate_run_frame(),
        Err(RuntimeError::InvalidRecoveryHydration)
    );
}

#[test]
fn durable_frame_recovery_boundary_rejects_unbounded_seed_entries() {
    let summary = RecoveryRuntimeSummary {
        run: RunId::new(25),
        first_seq: EventSeq::new(0),
        last_seq: EventSeq::new(1),
        workflow: None,
        steps_started: 2,
        steps_succeeded: 0,
        actions_scheduled: 0,
        actions_resolved: 0,
        suspensions: 0,
        slots_written: 0,
        terminal: None,
    };
    let seed = RecoveryFrameSeed {
        summary,
        first_step: StepIdx::ZERO,
        step_count: 1,
        slot_count: 0,
        pc: StepIdx::ZERO,
        steps: vec![
            RecoveredStepEntry {
                step: StepIdx::ZERO,
                state: RecoveredStepState::Running,
            },
            RecoveredStepEntry {
                step: StepIdx::ZERO,
                state: RecoveredStepState::Succeeded,
            },
        ],
        slots: Vec::new(),
        pending_actions: Vec::new(),
        unsupported: UnsupportedRecoveryState::SUPPORTED,
    };
    let boundary = DurableFrameRecoveryBoundary::from_seed(seed);

    assert_eq!(
        boundary.hydrate_run_frame(),
        Err(RuntimeError::InvalidRecoveryHydration)
    );
}

#[test]
fn seed_shape_rejects_zero_step_count() {
    let mut seed = shape_validation_seed();
    seed.step_count = 0;
    seed.steps = Vec::new();
    seed.slots = Vec::new();

    assert_invalid_seed_shape(seed);
}

#[test]
fn seed_shape_rejects_first_step_out_of_bounds() {
    let mut seed = shape_validation_seed();
    seed.first_step = StepIdx::new(2);

    assert_invalid_seed_shape(seed);
}

#[test]
fn seed_shape_rejects_program_counter_out_of_bounds() {
    let mut seed = shape_validation_seed();
    seed.pc = StepIdx::new(2);

    assert_invalid_seed_shape(seed);
}

#[test]
fn seed_shape_rejects_slots_len_over_slot_count() {
    let mut seed = shape_validation_seed();
    seed.slot_count = 1;
    seed.slots = vec![
        recovered_slot(SlotIdx::ZERO, 1),
        recovered_slot(SlotIdx::ZERO, 2),
    ];

    assert_invalid_seed_shape(seed);
}

#[test]
fn seed_shape_rejects_slot_index_out_of_bounds() {
    let mut seed = shape_validation_seed();
    seed.slot_count = 1;
    seed.slots = vec![recovered_slot(SlotIdx::new(1), 1)];

    assert_invalid_seed_shape(seed);
}

#[test]
fn seed_shape_rejects_pending_actions_len_over_step_count() {
    let mut seed = shape_validation_seed();
    seed.step_count = 1;
    seed.pending_actions = vec![
        recovered_pending_action(StepIdx::ZERO, 1),
        recovered_pending_action(StepIdx::ZERO, 2),
    ];

    assert_invalid_seed_shape(seed);
}

#[test]
fn seed_shape_rejects_pending_action_step_out_of_bounds() {
    let mut seed = shape_validation_seed();
    seed.step_count = 1;
    seed.pending_actions = vec![recovered_pending_action(StepIdx::new(1), 1)];

    assert_invalid_seed_shape(seed);
}

#[test]
fn seed_shape_rejects_duplicate_step_keys() {
    let mut seed = shape_validation_seed();
    seed.steps = vec![
        RecoveredStepEntry {
            step: StepIdx::ZERO,
            state: RecoveredStepState::Running,
        },
        RecoveredStepEntry {
            step: StepIdx::ZERO,
            state: RecoveredStepState::Succeeded,
        },
    ];

    assert_invalid_seed_shape(seed);
}

#[test]
fn recovery_boundary_factory_preserves_storage_cannot_resume_witness_on_invalid_shape() {
    let mut seed = shape_validation_seed();
    seed.steps = vec![
        RecoveredStepEntry {
            step: StepIdx::ZERO,
            state: RecoveredStepState::Waiting,
        },
        RecoveredStepEntry {
            step: StepIdx::ZERO,
            state: RecoveredStepState::Succeeded,
        },
    ];
    let hydration = RecoveryHydration::from_frame_seed(seed);
    let boundary = recovery_boundary_from_hydration(hydration);
    let cannot_resume = RecoveryCannotResumeState {
        pending_timers: true,
        workflow_missing: true,
        store_missing: true,
        action_attempts_missing: true,
        admission_missing: true,
        collect_states_missing: true,
        action_contracts_missing: true,
        action_abi_digests_missing: true,
        ..RecoveryCannotResumeState::RESUMABLE
    };

    assert_eq!(
        boundary.resume_status(),
        RecoveryResumeStatus::CannotResume(cannot_resume)
    );
    assert_eq!(
        boundary.hydrate_run_frame(),
        Err(RuntimeError::InvalidRecoveryHydration)
    );
}

#[test]
fn seed_shape_rejects_duplicate_slot_keys() {
    let mut seed = shape_validation_seed();
    seed.slots = vec![
        recovered_slot(SlotIdx::new(1), 1),
        recovered_slot(SlotIdx::new(1), 2),
    ];

    assert_invalid_seed_shape(seed);
}

#[test]
fn seed_shape_rejects_duplicate_pending_action_step_keys() {
    let mut seed = shape_validation_seed();
    seed.pending_actions = vec![
        recovered_pending_action(StepIdx::new(1), 1),
        recovered_pending_action(StepIdx::new(1), 2),
    ];

    assert_invalid_seed_shape(seed);
}

#[test]
fn durable_frame_recovery_boundary_rejects_unsupported_action_payloads() {
    let summary = RecoveryRuntimeSummary {
        run: RunId::new(23),
        first_seq: EventSeq::new(0),
        last_seq: EventSeq::new(1),
        workflow: None,
        steps_started: 1,
        steps_succeeded: 0,
        actions_scheduled: 1,
        actions_resolved: 0,
        suspensions: 0,
        slots_written: 0,
        terminal: None,
    };
    let seed = RecoveryFrameSeed {
        summary,
        first_step: StepIdx::ZERO,
        step_count: 1,
        slot_count: 0,
        pc: StepIdx::ZERO,
        steps: vec![RecoveredStepEntry {
            step: StepIdx::ZERO,
            state: RecoveredStepState::Running,
        }],
        slots: Vec::new(),
        pending_actions: Vec::new(),
        unsupported: UnsupportedRecoveryState {
            slot_values: false,
            slot_taint: false,
            action_payloads: true,
            pending_actions: false,
        },
    };
    let boundary = DurableFrameRecoveryBoundary::from_seed(seed);

    assert_eq!(
        boundary.hydrate_run_frame(),
        Err(RuntimeError::RecoveryCannotResume {
            reason: String::from("action_payloads")
        })
    );
}

#[test]
fn durable_frame_recovery_boundary_rejects_frame_only_slot_value_and_taint() {
    let run = RunId::new(22);
    let summary = RecoveryRuntimeSummary {
        run,
        first_seq: EventSeq::new(0),
        last_seq: EventSeq::new(2),
        workflow: Some(WorkflowDigest::from_bytes([8; 32])),
        steps_started: 1,
        steps_succeeded: 1,
        actions_scheduled: 0,
        actions_resolved: 0,
        suspensions: 0,
        slots_written: 1,
        terminal: None,
    };
    let seed = RecoveryFrameSeed {
        summary,
        first_step: StepIdx::ZERO,
        step_count: 1,
        slot_count: 2,
        pc: StepIdx::ZERO,
        steps: vec![RecoveredStepEntry {
            step: StepIdx::ZERO,
            state: RecoveredStepState::Succeeded,
        }],
        slots: vec![vb_storage::recovery::RecoveredSlotEntry {
            slot: SlotIdx::new(1),
            value: SlotValue::I64(86),
            taint: Taint::Secret,
        }],
        pending_actions: Vec::new(),
        unsupported: UnsupportedRecoveryState {
            slot_values: false,
            slot_taint: false,
            action_payloads: false,
            pending_actions: false,
        },
    };
    let boundary = DurableFrameRecoveryBoundary::from_seed(seed);
    let cannot_resume = RecoveryCannotResumeState {
        workflow_missing: true,
        store_missing: true,
        action_attempts_missing: true,
        admission_missing: true,
        collect_states_missing: true,
        action_contracts_missing: true,
        action_abi_digests_missing: true,
        ..RecoveryCannotResumeState::RESUMABLE
    };
    assert_eq!(boundary.cannot_resume_state(), cannot_resume);
    assert_eq!(
        boundary.hydrate_run_frame(),
        Err(RuntimeError::RecoveryCannotResume {
            reason: String::from("workflow_missing")
        })
    );
}

#[test]
fn recovery_boundary_factory_selects_summary_for_summary_variant() {
    let summary = RecoveryRuntimeSummary {
        run: RunId::new(19),
        first_seq: EventSeq::new(0),
        last_seq: EventSeq::new(0),
        workflow: None,
        steps_started: 0,
        steps_succeeded: 0,
        actions_scheduled: 0,
        actions_resolved: 0,
        suspensions: 0,
        slots_written: 0,
        terminal: None,
    };
    let hydration = RecoveryHydration::Summary(summary);
    let boundary = recovery_boundary_from_hydration(hydration);

    assert_eq!(boundary.summary(), summary);
    assert_eq!(
        boundary.hydrate_run_frame(),
        Err(RuntimeError::UnsupportedFullRecoveryHydration)
    );
}

#[test]
fn recovery_boundary_factory_selects_frame_for_frame_seed_variant() {
    let run = RunId::new(20);
    let summary = RecoveryRuntimeSummary {
        run,
        first_seq: EventSeq::new(0),
        last_seq: EventSeq::new(2),
        workflow: Some(WorkflowDigest::from_bytes([6; 32])),
        steps_started: 1,
        steps_succeeded: 1,
        actions_scheduled: 0,
        actions_resolved: 0,
        suspensions: 0,
        slots_written: 0,
        terminal: None,
    };
    let seed = RecoveryFrameSeed {
        summary,
        first_step: StepIdx::ZERO,
        step_count: 2,
        slot_count: 4,
        pc: StepIdx::new(1),
        steps: vec![
            RecoveredStepEntry {
                step: StepIdx::ZERO,
                state: RecoveredStepState::Succeeded,
            },
            RecoveredStepEntry {
                step: StepIdx::new(1),
                state: RecoveredStepState::Running,
            },
        ],
        slots: Vec::new(),
        pending_actions: Vec::new(),
        unsupported: UnsupportedRecoveryState {
            slot_values: false,
            slot_taint: false,
            action_payloads: false,
            pending_actions: false,
        },
    };
    let hydration = RecoveryHydration::from_frame_seed(seed);
    let boundary = recovery_boundary_from_hydration(hydration);

    assert_eq!(boundary.summary(), summary);
    let cannot_resume = RecoveryCannotResumeState {
        workflow_missing: true,
        store_missing: true,
        action_attempts_missing: true,
        admission_missing: true,
        collect_states_missing: true,
        action_contracts_missing: true,
        action_abi_digests_missing: true,
        ..RecoveryCannotResumeState::RESUMABLE
    };
    assert_eq!(
        boundary.resume_status(),
        RecoveryResumeStatus::CannotResume(cannot_resume)
    );
    assert_eq!(
        boundary.hydrate_run_frame(),
        Err(RuntimeError::RecoveryCannotResume {
            reason: String::from("workflow_missing")
        })
    );
}

#[test]
fn recovery_boundary_factory_frame_seed_round_trips_summary() {
    let summary = RecoveryRuntimeSummary {
        run: RunId::new(21),
        first_seq: EventSeq::new(0),
        last_seq: EventSeq::new(5),
        workflow: Some(WorkflowDigest::from_bytes([7; 32])),
        steps_started: 3,
        steps_succeeded: 2,
        actions_scheduled: 1,
        actions_resolved: 1,
        suspensions: 0,
        slots_written: 2,
        terminal: Some(RecoveryTerminalState::Finished {
            result: SlotIdx::new(1),
        }),
    };
    let seed = RecoveryFrameSeed {
        summary,
        first_step: StepIdx::ZERO,
        step_count: 3,
        slot_count: 2,
        pc: StepIdx::new(2),
        steps: vec![
            RecoveredStepEntry {
                step: StepIdx::ZERO,
                state: RecoveredStepState::Succeeded,
            },
            RecoveredStepEntry {
                step: StepIdx::new(1),
                state: RecoveredStepState::Succeeded,
            },
            RecoveredStepEntry {
                step: StepIdx::new(2),
                state: RecoveredStepState::Running,
            },
        ],
        slots: Vec::new(),
        pending_actions: Vec::new(),
        unsupported: UnsupportedRecoveryState {
            slot_values: true,
            slot_taint: true,
            action_payloads: true,
            pending_actions: false,
        },
    };
    let hydration = RecoveryHydration::from_frame_seed(seed);
    let boundary = recovery_boundary_from_hydration(hydration);

    let recovered_summary = boundary.summary();
    assert_eq!(recovered_summary.run, summary.run);
    assert_eq!(recovered_summary.steps_started, summary.steps_started);
    assert_eq!(recovered_summary.steps_succeeded, summary.steps_succeeded);
    assert_eq!(recovered_summary.terminal, summary.terminal);
}

#[test]
fn pending_actions_fail_closed_with_typed_cannot_resume_state() {
    let run = RunId::new(24);
    let pending_action = RecoveredPendingAction {
        step: StepIdx::new(2),
        action: ActionId::new(7),
    };
    let summary = RecoveryRuntimeSummary {
        run,
        first_seq: EventSeq::new(0),
        last_seq: EventSeq::new(4),
        workflow: Some(WorkflowDigest::from_bytes([9; 32])),
        steps_started: 3,
        steps_succeeded: 2,
        actions_scheduled: 1,
        actions_resolved: 0,
        suspensions: 1,
        slots_written: 0,
        terminal: None,
    };
    let seed = RecoveryFrameSeed {
        summary,
        first_step: StepIdx::ZERO,
        step_count: 4,
        slot_count: 0,
        pc: StepIdx::new(2),
        steps: vec![
            RecoveredStepEntry {
                step: StepIdx::ZERO,
                state: RecoveredStepState::Succeeded,
            },
            RecoveredStepEntry {
                step: StepIdx::new(1),
                state: RecoveredStepState::Succeeded,
            },
            RecoveredStepEntry {
                step: StepIdx::new(2),
                state: RecoveredStepState::Asking,
            },
        ],
        slots: Vec::new(),
        pending_actions: vec![pending_action],
        unsupported: UnsupportedRecoveryState {
            slot_values: false,
            slot_taint: false,
            action_payloads: false,
            pending_actions: true,
        },
    };
    let boundary = DurableFrameRecoveryBoundary::from_seed(seed);

    let cannot_resume = RecoveryCannotResumeState {
        pending_actions: true,
        pending_asks: true,
        workflow_missing: true,
        store_missing: true,
        action_attempts_missing: true,
        admission_missing: true,
        collect_states_missing: true,
        action_contracts_missing: true,
        action_abi_digests_missing: true,
        ..RecoveryCannotResumeState::RESUMABLE
    };
    assert_eq!(boundary.cannot_resume_state(), cannot_resume);
    assert_eq!(
        boundary.resume_status(),
        RecoveryResumeStatus::CannotResume(cannot_resume)
    );
    assert_eq!(
        boundary.hydrate_run_frame(),
        Err(RuntimeError::RecoveryCannotResume {
            reason: String::from("pending_actions")
        })
    );
    assert!(boundary.unsupported_state().pending_actions);
}

/// Behavior test proving the hydration gap: no FullRunState variant,
/// no Resumable status, and no full RunState hydration from durable evidence.
/// This test verifies the current gap and provides the target for vb-h5j05.
#[test]
fn hydration_gap_full_run_state_not_yet_implemented() {
    // 1. A fully-supported frame seed (all storage flags false, no pending)
    let run = RunId::new(100);
    let summary = RecoveryRuntimeSummary {
        run,
        first_seq: EventSeq::new(0),
        last_seq: EventSeq::new(3),
        workflow: Some(WorkflowDigest::from_bytes([0xAA; 32])),
        steps_started: 2,
        steps_succeeded: 1,
        actions_scheduled: 0,
        actions_resolved: 0,
        suspensions: 0,
        slots_written: 1,
        terminal: None,
    };
    let seed = RecoveryFrameSeed {
        summary,
        first_step: StepIdx::ZERO,
        step_count: 2,
        slot_count: 1,
        pc: StepIdx::new(1),
        steps: vec![
            RecoveredStepEntry {
                step: StepIdx::ZERO,
                state: RecoveredStepState::Succeeded,
            },
            RecoveredStepEntry {
                step: StepIdx::new(1),
                state: RecoveredStepState::Succeeded,
            },
        ],
        slots: vec![RecoveredSlotEntry {
            slot: SlotIdx::new(0),
            value: SlotValue::I64(42),
            taint: Taint::Clean,
        }],
        pending_actions: Vec::new(),
        unsupported: UnsupportedRecoveryState::SUPPORTED,
    };

    // Verify the seed can hydrate a frame but cannot resume a live RunState
    // until runtime-only components are recovered.
    let cannot_resume = seed.cannot_resume_state();
    assert_eq!(cannot_resume.is_resumable(), false);
    assert_eq!(cannot_resume.workflow_missing, true);

    // 2. The runtime boundary refuses live frame hydration until the full
    //    RunState components are recoverable.
    let boundary = DurableFrameRecoveryBoundary::from_seed(seed.clone());
    let frame_result = boundary.hydrate_run_frame();
    assert_eq!(
        frame_result,
        Err(crate::RuntimeError::RecoveryCannotResume {
            reason: String::from("workflow_missing")
        })
    );

    // 3. Runtime boundary reports CannotResume because the frame seed lacks
    //    full-RunState fields. After vb-h5j05: this should return
    //    Resumable(full_run_state) when all full-RunState fields are also
    //    recoverable.
    match boundary.resume_status() {
        RecoveryResumeStatus::CannotResume(_) => {
            // Frame seed alone cannot resume because full RunState fields
            // (workflow, store, action_attempts, admission, collect_states,
            // action_contracts) are not represented by durable events.
            // The typed cannot-resume state records the expected gap before
            // vb-h5j05 is implemented.
        }
        RecoveryResumeStatus::SummaryOnly => {
            assert!(false, "Expected CannotResume, got SummaryOnly");
        }
    }

    // 4. TODO (vb-h5j05): After FullRunState variant exists:
    //    let hydration = RecoveryHydration::FullRunState(full_state);
    //    let boundary = recovery_boundary_from_hydration(hydration);
    //    assert!(matches!(boundary.resume_status(), RecoveryResumeStatus::Resumable(_)));
}

// =============================================================================
// vb-hz9v8 (finding C): run_is_currently_terminal attempt/suffix classification
// =============================================================================

fn rcp_event(run: RunId, seq: u64, attempt: u16) -> vb_storage::JournalEvent {
    vb_storage::JournalEvent::RetryCheckpoint {
        run,
        seq: EventSeq::new(seq),
        attempt,
        step: StepIdx::ZERO,
        payload_digest: [0u8; 32],
        payload: Vec::new(),
    }
}

fn failed_event(run: RunId, seq: u64, attempt: u16) -> vb_storage::JournalEvent {
    vb_storage::JournalEvent::RunFailedEvent {
        run,
        seq: EventSeq::new(seq),
        attempt,
    }
}

fn started_event(run: RunId, seq: u64, attempt: u16) -> vb_storage::JournalEvent {
    vb_storage::JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(seq),
        step: StepIdx::ZERO,
        attempt,
    }
}

fn finished_event(run: RunId, seq: u64, attempt: u16) -> vb_storage::JournalEvent {
    vb_storage::JournalEvent::RunFinished {
        run,
        seq: EventSeq::new(seq),
        result: SlotIdx::ZERO,
        attempt,
    }
}

#[test]
fn terminal_gate_failed_run_with_checkpoint_is_terminal() {
    let run = RunId::new(27_001);
    // RunFailed(1) followed by RetryCheckpoint(2), no further events: the checkpoint's
    // future attempt must not hide the current terminal RunFailed.
    let events = vec![failed_event(run, 0, 1), rcp_event(run, 1, 2)];
    assert!(super::run_is_currently_terminal(&events));
}

#[test]
fn terminal_gate_explicitly_retried_active_run_is_not_terminal() {
    let run = RunId::new(27_002);
    // RunFailed(1), RetryCheckpoint(2), then a genuine attempt-2 execution: the stale
    // attempt-1 terminal must not block resumption.
    let events = vec![
        failed_event(run, 0, 1),
        rcp_event(run, 1, 2),
        started_event(run, 2, 2),
    ];
    assert!(!super::run_is_currently_terminal(&events));
}

#[test]
fn terminal_gate_finished_run_is_terminal() {
    let run = RunId::new(27_003);
    let events = vec![finished_event(run, 0, 1)];
    assert!(super::run_is_currently_terminal(&events));
}

#[test]
fn terminal_gate_suspended_run_without_terminal_is_not_terminal() {
    let run = RunId::new(27_004);
    let events = vec![started_event(run, 0, 1)];
    assert!(!super::run_is_currently_terminal(&events));
}

#[test]
fn recovery_reconstructs_action_attempts_and_journal_bytes() -> Result<(), String> {
    let run = RunId::new(27_005);
    let events = vec![
        vb_storage::JournalEvent::ActionFailedEvent {
            run,
            seq: EventSeq::ZERO,
            step: StepIdx::new(1),
            action: ActionId::new(0),
            attempt: 3,
        },
        vb_storage::JournalEvent::ActionFailedEvent {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::new(1),
            action: ActionId::new(0),
            attempt: 2,
        },
    ];
    let attempts = super::recover_action_attempts(&events, 2);
    assert_eq!(attempts.get(0).copied(), Some(0));
    assert_eq!(attempts.get(1).copied(), Some(3));
    let bytes = super::recover_journal_bytes_written(&events).map_err(|error| error.to_string())?;
    assert!(bytes > 0);
    Ok(())
}

#[test]
fn recovery_accounting_includes_abandoned_and_completed_and_checks_length() -> Result<(), String> {
    let run = RunId::new(27_006);
    let seq = vb_core::ids::SeqNo::new(1);
    let action = ActionId::new(0);
    let abandoned_ticket = vb_core::action::ActionTicket {
        run,
        step: StepIdx::ZERO,
        seq,
        action,
        run_attempt: 1,
        attempt: 4,
        idempotency_key: vb_core::action::compute_action_idempotency_key(run, 1, seq, action),
        capacity: 5,
        fencing_token: 1,
    };
    let events = vec![
        vb_storage::JournalEvent::ActionAbandoned {
            run,
            seq: EventSeq::ZERO,
            ticket: abandoned_ticket,
        },
        vb_storage::JournalEvent::ActionCompletedEvent {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::new(1),
            action,
            attempt: 2,
        },
    ];
    let attempts = super::recover_action_attempts(&events, 2);
    assert_eq!(attempts.first().copied(), Some(4));
    assert_eq!(attempts.get(1).copied(), Some(2));

    let mismatched = super::recover_admission_accounting(None, Some(Box::new([1])), Some(0), 2);
    assert_eq!(
        mismatched,
        Err(RuntimeError::RecoveryCannotResume {
            reason: String::from("action_attempts_length_mismatch"),
        })
    );
    Ok(())
}

#[test]
fn classify_full_recovery_rejects_out_of_range_boundary_seq() {
    let run = RunId::new(27_007);
    let seed = RecoveryFrameSeed {
        summary: RecoveryRuntimeSummary {
            run,
            first_seq: EventSeq::new(2),
            last_seq: EventSeq::new(4),
            workflow: None,
            steps_started: 1,
            steps_succeeded: 0,
            actions_scheduled: 0,
            actions_resolved: 0,
            suspensions: 1,
            slots_written: 0,
            terminal: None,
        },
        first_step: StepIdx::ZERO,
        step_count: 1,
        slot_count: 1,
        pc: StepIdx::ZERO,
        steps: vec![RecoveredStepEntry {
            step: StepIdx::ZERO,
            state: RecoveredStepState::Asking,
        }],
        slots: Vec::new(),
        pending_actions: Vec::new(),
        unsupported: UnsupportedRecoveryState::SUPPORTED,
    };
    let out_of_range_ask = super::RecoveredRunBoundary::from_open_ask(
        super::RecoveredOpenAsk::new(StepIdx::ZERO, EventSeq::new(9)),
    );
    let state = super::classify_full_recovery_resume(&seed, out_of_range_ask, &[], None);
    assert!(state.pending_asks);
    assert!(!state.is_resumable());

    let out_of_range_timer = super::RecoveredRunBoundary::from_waiting_timer(
        super::RecoveredTimerSuspension::new(StepIdx::ZERO, EventSeq::new(1)),
    );
    let timer_state = super::classify_full_recovery_resume(&seed, out_of_range_timer, &[], None);
    assert!(timer_state.pending_timers);
    assert!(!timer_state.is_resumable());
}
