#[test]
fn runtime_counters_snapshot_starts_at_zero() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(3) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let snap = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap.runs_submitted, 0);
    proptest::prop_assert_eq!(snap.runs_completed, 0);
    proptest::prop_assert_eq!(snap.runs_failed, 0);
    proptest::prop_assert_eq!(snap.steps_executed, 0);
    Ok(())
}

#[test]
fn runtime_submit_compiled_delegates_to_submit_direct() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let Some(wf) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = vb_core::ids::RunId::new(42);
    proptest::prop_assert_eq!(runtime.submit_compiled(run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let snap = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap.runs_submitted, 1);
    proptest::prop_assert_eq!(snap.runs_completed, 1);
    Ok(())
}

#[test]
fn runtime_fail_action_routes_to_run_shard() -> proptest::test_runner::TestCaseResult {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(
        NonZeroUsize::new(2).ok_or_else(|| proptest::test_runner::TestCaseError::fail("shards"))?,
        runtime_config(),
    )?;
    let run = RunId::new(1);
    let workflow = suspended_workflow().ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("suspended workflow must compile")
    })?;
    submit_suspended(&runtime, run, workflow)?;
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let ticket = runtime
        .lookup_pending_action_ticket(run, 0)
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("Do must issue an action ticket")
        })?;
    proptest::prop_assert_eq!(runtime.shard_status(1)?.command_queue_depth, 0);
    let failure = ActionFailureCode::Rejected.into();
    proptest::prop_assert_eq!(runtime.fail_action(ticket, failure), Ok(()));
    proptest::prop_assert_eq!(runtime.shard_status(0)?.command_queue_depth, 0);
    proptest::prop_assert_eq!(runtime.shard_status(1)?.command_queue_depth, 1);
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert_eq!(runtime.lookup_pending_action_ticket(run, 0), None);
    proptest::prop_assert_eq!(runtime.counters_snapshot().runs_failed, 1);
    Ok(())
}

#[test]
fn runtime_answer_ask_routes_to_run_shard() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let run = vb_core::ids::RunId::new(1);
    let Some(wf) = ask_waiting_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(submit_ask_waiting(&runtime, run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let ticket = runtime
        .lookup_pending_ask_ticket(run, StepIdx::new(2))
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("suspended ask must issue a ticket")
        })?;
    let answer = AskAnswer {
        ticket,
        answer_slot: SlotIdx::new(2),
        value: SlotValue::Bool(true),
        taint: Taint::Clean,
        encoded_len: 1u32,
    };
    proptest::prop_assert_eq!(runtime.answer_ask(answer), Ok(()));
    Ok(())
}

#[derive(Debug, Default)]
struct GateDecisionTestJournal {
    decisions: Mutex<Vec<GateOutcomeRecord>>,
    opened: Mutex<Vec<(ManualGate, u64, ApproverId)>>,
    bound_decisions: Mutex<Vec<BoundGateOutcomeRecord>>,
    bound_opened: Mutex<Vec<(BoundManualGate, u64, ApproverId)>>,
}

impl GateDecisionTestJournal {
    fn shared() -> Arc<Self> {
        Arc::new(Self::default())
    }

    fn decisions(&self) -> crate::RuntimeResult<Vec<GateOutcomeRecord>> {
        self.decisions
            .lock()
            .map(|calls| calls.clone())
            .map_err(|_| RuntimeError::JournalPoisoned)
    }

    fn bound_decisions(&self) -> crate::RuntimeResult<Vec<BoundGateOutcomeRecord>> {
        self.bound_decisions
            .lock()
            .map(|calls| calls.clone())
            .map_err(|_| RuntimeError::JournalPoisoned)
    }
}

impl RuntimeJournal for GateDecisionTestJournal {
    fn durability_profile(&self) -> Option<vb_storage::DurabilityProfile> {
        Some(vb_storage::DurabilityProfile::Volatile)
    }

    fn append(&self, _event: RuntimeJournalEvent) -> crate::RuntimeResult<()> {
        Ok(())
    }

    fn append_sequenced_batch(
        &self,
        events: &[RuntimeJournalEvent],
        _start_seq: vb_storage::EventSeq,
    ) -> crate::RuntimeResult<()> {
        for event in events {
            self.append(event.clone())?;
        }
        Ok(())
    }

    fn append_gate_decision_strict(
        &self,
        record: GateOutcomeRecord,
        _seq: vb_storage::EventSeq,
    ) -> crate::RuntimeResult<()> {
        self.decisions
            .lock()
            .map_err(|_| RuntimeError::JournalPoisoned)?
            .push(record);
        Ok(())
    }

    fn append_gate_opened_strict(
        &self,
        gate: ManualGate,
        opened_at_ms: u64,
        requester: ApproverId,
        _seq: vb_storage::EventSeq,
    ) -> crate::RuntimeResult<()> {
        self.opened
            .lock()
            .map_err(|_| RuntimeError::JournalPoisoned)?
            .push((gate, opened_at_ms, requester));
        Ok(())
    }

    fn append_gate_opened_bound_strict(
        &self,
        gate: BoundManualGate,
        opened_at_ms: u64,
        requester: ApproverId,
        _seq: vb_storage::EventSeq,
    ) -> crate::RuntimeResult<()> {
        self.bound_opened
            .lock()
            .map_err(|_| RuntimeError::JournalPoisoned)?
            .push((gate, opened_at_ms, requester));
        Ok(())
    }

    fn append_gate_decision_bound_strict(
        &self,
        record: BoundGateOutcomeRecord,
        _seq: vb_storage::EventSeq,
    ) -> crate::RuntimeResult<()> {
        self.bound_decisions
            .lock()
            .map_err(|_| RuntimeError::JournalPoisoned)?
            .push(record);
        Ok(())
    }

    fn append_gate_decision_bound_failing_run_strict(
        &self,
        record: BoundGateOutcomeRecord,
        _seq: vb_storage::EventSeq,
        failure: &[RuntimeJournalEvent],
    ) -> crate::RuntimeResult<()> {
        self.bound_decisions
            .lock()
            .map_err(|_| RuntimeError::JournalPoisoned)?
            .push(record);
        failure
            .iter()
            .try_for_each(|event| self.append(event.clone()))
    }

    fn probe(&self) -> crate::RuntimeResult<()> {
        Ok(())
    }
}

fn gate_digest(byte: u8) -> GateDigest {
    GateDigest::from_bytes([byte; 32])
}

fn gate_role() -> Result<ApproverRole, proptest::test_runner::TestCaseError> {
    ApproverRole::new("deploy-approver".to_string())
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected a value"))
}

fn gate_person(value: &str) -> Result<ApproverId, proptest::test_runner::TestCaseError> {
    ApproverId::new(value.to_string())
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected a value"))
}

fn gate_fixture(run: RunId, id: u64) -> Result<ManualGate, proptest::test_runner::TestCaseError> {
    Ok(ManualGate {
        id: GateId::new(id),
        run,
        action: ActionId::new(9),
        risk: RiskClass::High,
        compensatable: false,
        required_role: gate_role()?,
        separation_of_duties: SeparationOfDuties::DistinctFromRequester,
        evidence_bundle_digest: gate_digest(1),
        prompt_digest: gate_digest(2),
        timeout_ms: 1_000,
        escalation_policy_digest: gate_digest(3),
        break_glass_allowed: true,
        approval_reason_required: true,
    })
}

fn gate_input_fixture(
    id: u64,
    decision: GateDecision,
) -> Result<GateDecisionInput, proptest::test_runner::TestCaseError> {
    Ok(GateDecisionInput {
        gate: GateId::new(id),
        decision,
        approver: gate_person("alice")?,
        approver_role: gate_role()?,
        requester: gate_person("bob")?,
        reason: Some("checked the rollout plan".to_string()),
        evidence_shown: true,
        evidence_bundle_digest: gate_digest(1),
        delegated_to: None,
        break_glass_justification: None,
        decided_at_ms: 500,
    })
}

fn gate_chain_workflow() -> Option<vb_core::workflow::CompiledWorkflow> {
    let mut nodes = Vec::new();
    for index in 0..9_u16 {
        nodes.push(vb_core::workflow::node(
            StepIdx::new(index),
            CompiledNodeKind::SetConst {
                value: ConstIdx::new(0),
            },
            Some(SlotIdx::ZERO),
            Some(StepIdx::new(index + 1)),
        ));
    }
    nodes.push(vb_core::workflow::node(
        StepIdx::new(9),
        CompiledNodeKind::Finish {
            result: SlotIdx::ZERO,
        },
        None,
        None,
    ));
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("chain_then_finish"),
        digest: WorkflowDigest::from_bytes([2; 32]),
        nodes: nodes.into_boxed_slice(),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([ConstValue::I64(0)]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([]),
    };
    let workflow = vb_core::workflow::CompiledWorkflow::try_from_parts(parts);
    assert_eq!(workflow.as_ref().map(|_| ()), Ok(()));
    workflow.ok()
}

fn running_runtime_with_open_gate(
    run: RunId,
    gate_id: u64,
) -> Result<(Runtime, Arc<GateDecisionTestJournal>), proptest::test_runner::TestCaseError> {
    let shard_count = NonZeroUsize::new(1)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("one shard"))?;
    let journal = GateDecisionTestJournal::shared();
    let mut runtime = Runtime::new(shard_count, runtime_config(), journal.clone())?;
    let workflow = gate_chain_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("chain workflow must compile"))?;
    proptest::prop_assert_eq!(runtime.submit_compiled(run, workflow), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let gate = gate_fixture(run, gate_id)?;
    let shard = runtime.shards.first_mut().ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("single-shard runtime must hold one shard")
    })?;
    proptest::prop_assert_eq!(shard.open_gate(gate, 0, gate_person("bob")?), Ok(()));
    Ok((runtime, journal))
}

#[test]
fn runtime_submit_gate_decision_approves_open_gate() -> proptest::test_runner::TestCaseResult {
    let _clock = crate::shard::helpers::timer::install_wall_clock_millis_guard(500);
    let run = RunId::new(93001);
    let (mut runtime, journal) = running_runtime_with_open_gate(run, 7)?;
    proptest::prop_assert_eq!(
        runtime.submit_gate_decision(run, gate_input_fixture(7, GateDecision::Approve)?),
        Ok(())
    );
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let shard = runtime.shards.first().ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("single-shard runtime must hold one shard")
    })?;
    proptest::prop_assert_eq!(
        shard.open_gate_for(run),
        None,
        "gate must close after the approved decision"
    );
    proptest::prop_assert_eq!(
        shard.runtime_state_get(run),
        Some(RuntimeState::Running),
        "run must resume after the approved decision"
    );
    let decisions = journal.decisions()?;
    proptest::prop_assert_eq!(
        decisions.len(),
        1,
        "approval must journal exactly one decision"
    );
    let decision = decisions.into_iter().next().ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("one decision must be journaled")
    })?;
    proptest::prop_assert_eq!(decision.outcome, GateOutcome::Approved);
    let receipt = decision.receipt.ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("approval must carry a receipt")
    })?;
    proptest::prop_assert_eq!(receipt.run, run);
    proptest::prop_assert_eq!(receipt.gate, GateId::new(7));
    proptest::prop_assert_eq!(receipt.decision, GateDecision::Approve);
    Ok(())
}

#[test]
fn runtime_submit_gate_decision_rejects_unknown_gate() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(93002);
    let shard_count = NonZeroUsize::new(1)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("one shard"))?;
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let workflow = gate_chain_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("chain workflow must compile"))?;
    proptest::prop_assert_eq!(runtime.submit_compiled(run, workflow), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert_eq!(
        runtime.submit_gate_decision(run, gate_input_fixture(7, GateDecision::Approve)?),
        Err(RuntimeError::GateNotOpen {
            gate: GateId::new(7)
        }),
        "a decision for a gate that was never opened must be rejected"
    );
    Ok(())
}

#[test]
fn runtime_submit_gate_decision_rejects_run_mismatch() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(93003);
    let other = RunId::new(93004);
    let (mut runtime, _journal) = running_runtime_with_open_gate(run, 7)?;
    let workflow = gate_chain_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("chain workflow must compile"))?;
    proptest::prop_assert_eq!(runtime.submit_compiled(other, workflow), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert_eq!(
        runtime.submit_gate_decision(other, gate_input_fixture(7, GateDecision::Approve)?),
        Err(RuntimeError::GateRunMismatch {
            gate: GateId::new(7),
            expected: run,
            actual: other,
        }),
        "a decision naming another run must be rejected with the typed mismatch"
    );
    let shard = runtime.shards.first().ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("single-shard runtime must hold one shard")
    })?;
    proptest::prop_assert_eq!(
        shard.open_gate_for(run),
        Some(GateId::new(7)),
        "gate must stay open after a rejected mismatched decision"
    );
    Ok(())
}

#[test]
fn runtime_submit_gate_decision_rejects_unknown_run() -> proptest::test_runner::TestCaseResult {
    let shard_count = NonZeroUsize::new(1)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("one shard"))?;
    let runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    proptest::prop_assert_eq!(
        runtime.submit_gate_decision(
            RunId::new(93005),
            gate_input_fixture(7, GateDecision::Approve)?
        ),
        Err(RuntimeError::RunNotFound),
        "a decision for a run the runtime does not own must be rejected"
    );
    Ok(())
}

#[test]
fn runtime_answer_ask_finds_run_on_migrated_shard() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(2) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let run = vb_core::ids::RunId::new(2);
    let home_index = runtime.shard_index(run);
    proptest::prop_assert_eq!(home_index, 0);
    let destination = 1usize;
    let Some(wf) = ask_waiting_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(submit_ask_waiting(&runtime, run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert!(runtime.shards[home_index].run_state_contains(run));
    let ticket_before = runtime.shards[home_index]
        .lookup_pending_ask_ticket(run, StepIdx::new(2))
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail(
                "source shard must issue a ticket before migration",
            )
        })?;
    proptest::prop_assert_eq!(
        migrate_active_run_for_test(&mut runtime, home_index, destination, run),
        Ok(())
    );
    let ticket = runtime
        .lookup_pending_ask_ticket(run, StepIdx::new(2))
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("migrated suspended ask must issue a ticket")
        })?;
    proptest::prop_assert_eq!(ticket, ticket_before);
    let answer = AskAnswer {
        ticket,
        answer_slot: SlotIdx::new(2),
        value: SlotValue::Bool(true),
        taint: Taint::Clean,
        encoded_len: 1u32,
    };
    proptest::prop_assert_eq!(runtime.answer_ask(answer), Ok(()));
    Ok(())
}

#[test]
fn runtime_answer_ask_returns_run_not_found_for_unknown_run()
-> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(2) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    proptest::prop_assert_eq!(
        runtime.lookup_pending_ask_ticket(vb_core::ids::RunId::new(424242), StepIdx::ZERO),
        None
    );
    Ok(())
}

#[test]
fn runtime_cancel_run_finds_run_on_migrated_shard() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(2) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let Some(run) = (1..=64)
        .map(vb_core::ids::RunId::new)
        .find(|candidate| runtime.shard_index(*candidate) == 0)
    else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "no run id in 1..=64 homes to shard 0",
        ));
    };
    let home_index = 0usize;
    let destination = 1usize;
    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(submit_suspended(&runtime, run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert!(runtime.shards[home_index].run_state_contains(run));
    proptest::prop_assert_eq!(
        migrate_active_run_for_test(&mut runtime, home_index, destination, run),
        Ok(())
    );
    proptest::prop_assert!(runtime.shards[destination].run_state_contains(run));
    proptest::prop_assert_eq!(runtime.cancel_run(run), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert!(!runtime.shards[destination].run_state_contains(run));
    let snap = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap.runs_failed, 1);
    Ok(())
}

#[test]
fn runtime_snapshot_run_finds_run_on_migrated_shard() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(2) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let Some(run) = (1..=64)
        .map(vb_core::ids::RunId::new)
        .find(|candidate| runtime.shard_index(*candidate) == 0)
    else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "no run id in 1..=64 homes to shard 0",
        ));
    };
    let home_index = 0usize;
    let destination = 1usize;
    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(submit_suspended(&runtime, run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert_eq!(
        migrate_active_run_for_test(&mut runtime, home_index, destination, run),
        Ok(())
    );
    proptest::prop_assert!(runtime.shards[destination].run_state_contains(run));
    proptest::prop_assert!(!runtime.shards[home_index].run_state_contains(run));
    proptest::prop_assert_eq!(
        runtime.shards[home_index].snapshot_run(run, 42),
        InspectResponse::NotFound {
            run,
            correlation: 42
        }
    );
    match runtime.snapshot_run(run, 42) {
        Ok(InspectResponse::Found(snapshot)) => {
            proptest::prop_assert_eq!(snapshot.run, run);
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected Found snapshot for migrated run, got {other:?}"
            )));
        }
    }
    Ok(())
}

#[test]
fn runtime_list_events_finds_run_on_migrated_shard() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(2) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let run = vb_core::ids::RunId::new(2);
    let home_index = runtime.shard_index(run);
    proptest::prop_assert_eq!(home_index, 0);
    let destination = 1usize;
    let Some(wf) = ask_waiting_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(submit_ask_waiting(&runtime, run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert!(runtime.shards[home_index].run_state_contains(run));
    proptest::prop_assert_eq!(
        migrate_active_run_for_test(&mut runtime, home_index, destination, run),
        Ok(())
    );
    let trace = runtime
        .shards
        .get(destination)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing migration destination"))?
        .trace_ring();
    proptest::prop_assert_eq!(
        runtime.list_events(run)?,
        trace.snapshot_for_run(run, trace.capacity())
    );
    Ok(())
}

#[test]
fn runtime_take_inspect_response_finds_run_on_migrated_shard()
-> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(2) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let run = vb_core::ids::RunId::new(2);
    let home_index = runtime.shard_index(run);
    proptest::prop_assert_eq!(home_index, 0);
    let destination = 1usize;
    let Some(wf) = ask_waiting_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(submit_ask_waiting(&runtime, run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert!(runtime.shards[home_index].run_state_contains(run));
    proptest::prop_assert_eq!(
        migrate_active_run_for_test(&mut runtime, home_index, destination, run),
        Ok(())
    );
    let result = runtime.take_inspect_response(run);
    proptest::prop_assert!(matches!(result, Ok(None)));
    Ok(())
}
