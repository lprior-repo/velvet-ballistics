use std::sync::{Arc, Mutex};

use vb_core::capability::CapabilitySet;
use vb_core::engine::EngineError;
use vb_core::ids::{ActionId, ConstIdx, RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::manual_gate::{
    ApproverId, ApproverRole, GateDecision, GateDecisionInput, GateDigest, GateId, GateOutcome,
    GateOutcomeRecord, ManualGate, RiskClass, SeparationOfDuties,
};
use vb_core::policy::RuntimePolicy;
use vb_core::value::{ConstValue, SlotValue};
use vb_core::workflow::{CompiledNodeKind, CompiledWorkflow, ResourceContract, WorkflowParts};
use vb_storage::EventSeq;

use crate::RuntimeError;
use crate::admission::RunAdmission;
use crate::engine::types::{EvidenceCollector, RuntimeEngineError, RuntimeSignal};
use crate::error::RuntimeResult;
use crate::journal::{RuntimeJournal, RuntimeJournalEvent};
use crate::shard::types::{OpenGate, RuntimeState, Shard, ShardCommand, ShardConfig};

use super::{ask_workflow, require_workflow, small_config, suspended_workflow, suspension_budget};

#[derive(Debug, Default)]
struct RecordingJournal {
    strict_calls: Mutex<Vec<(GateOutcomeRecord, vb_storage::EventSeq)>>,
    gate_failures: Mutex<Vec<(GateOutcomeRecord, EventSeq, Vec<RuntimeJournalEvent>)>>,
    budget_failures: Mutex<Vec<(EventSeq, Vec<RuntimeJournalEvent>)>>,
    opened_calls: Mutex<Vec<(ManualGate, u64, ApproverId, vb_storage::EventSeq)>>,
    strict_error: Mutex<Option<RuntimeError>>,
    failure_error: Mutex<Option<RuntimeError>>,
}

impl RecordingJournal {
    fn shared() -> Arc<Self> {
        Arc::new(Self::default())
    }

    fn strict_calls(&self) -> RuntimeResult<Vec<(GateOutcomeRecord, vb_storage::EventSeq)>> {
        let calls = self
            .strict_calls
            .lock()
            .map_err(|_| RuntimeError::JournalPoisoned)?;
        Ok(calls.clone())
    }

    fn gate_failures(
        &self,
    ) -> RuntimeResult<Vec<(GateOutcomeRecord, EventSeq, Vec<RuntimeJournalEvent>)>> {
        self.gate_failures
            .lock()
            .map(|pairs| pairs.clone())
            .map_err(|_| RuntimeError::JournalPoisoned)
    }

    fn budget_failures(&self) -> RuntimeResult<Vec<(EventSeq, Vec<RuntimeJournalEvent>)>> {
        self.budget_failures
            .lock()
            .map(|events| events.clone())
            .map_err(|_| RuntimeError::JournalPoisoned)
    }

    fn refuse_next_failure_write(&self, error: RuntimeError) -> RuntimeResult<()> {
        *self
            .failure_error
            .lock()
            .map_err(|_| RuntimeError::JournalPoisoned)? = Some(error);
        Ok(())
    }

    fn accept_failure_write(&self) -> RuntimeResult<()> {
        self.failure_error
            .lock()
            .map_err(|_| RuntimeError::JournalPoisoned)?
            .take()
            .map_or(Ok(()), Err)
    }

    fn opened_calls(
        &self,
    ) -> RuntimeResult<Vec<(ManualGate, u64, ApproverId, vb_storage::EventSeq)>> {
        let calls = self
            .opened_calls
            .lock()
            .map_err(|_| RuntimeError::JournalPoisoned)?;
        Ok(calls.clone())
    }

    fn set_strict_error(&self, err: RuntimeError) -> RuntimeResult<()> {
        let mut slot = self
            .strict_error
            .lock()
            .map_err(|_| RuntimeError::JournalPoisoned)?;
        *slot = Some(err);
        Ok(())
    }
}

impl RuntimeJournal for RecordingJournal {
    fn durability_profile(&self) -> Option<vb_storage::DurabilityProfile> {
        Some(vb_storage::DurabilityProfile::Volatile)
    }

    fn append(&self, _event: RuntimeJournalEvent) -> RuntimeResult<()> {
        Ok(())
    }

    fn append_sequenced(&self, event: RuntimeJournalEvent, seq: EventSeq) -> RuntimeResult<()> {
        self.append_sequenced_batch(&[event], seq)
    }

    fn append_sequenced_batch(
        &self,
        events: &[RuntimeJournalEvent],
        start_seq: EventSeq,
    ) -> RuntimeResult<()> {
        if matches!(events, [RuntimeJournalEvent::RunFailed { .. }, ..]) {
            self.accept_failure_write()?;
            self.budget_failures
                .lock()
                .map_err(|_| RuntimeError::JournalPoisoned)?
                .push((start_seq, events.to_vec()));
            return Ok(());
        }
        for event in events {
            self.append(event.clone())?;
        }
        Ok(())
    }

    fn append_gate_decision_strict(
        &self,
        record: GateOutcomeRecord,
        seq: vb_storage::EventSeq,
    ) -> RuntimeResult<()> {
        let mut err_slot = self
            .strict_error
            .lock()
            .map_err(|_| RuntimeError::JournalPoisoned)?;

        let pending_err = err_slot.take();

        let mut calls = self
            .strict_calls
            .lock()
            .map_err(|_| RuntimeError::JournalPoisoned)?;
        calls.push((record, seq));

        if let Some(err) = pending_err {
            return Err(err);
        }
        Ok(())
    }

    fn append_gate_decision_failing_run_strict(
        &self,
        record: GateOutcomeRecord,
        seq: EventSeq,
        failure: &[RuntimeJournalEvent],
    ) -> RuntimeResult<()> {
        self.accept_failure_write()?;
        self.gate_failures
            .lock()
            .map_err(|_| RuntimeError::JournalPoisoned)?
            .push((record, seq, failure.to_vec()));
        Ok(())
    }

    fn append_gate_opened_strict(
        &self,
        gate: ManualGate,
        opened_at_ms: u64,
        requester: ApproverId,
        seq: vb_storage::EventSeq,
    ) -> RuntimeResult<()> {
        let mut err_slot = self
            .strict_error
            .lock()
            .map_err(|_| RuntimeError::JournalPoisoned)?;

        let pending_err = err_slot.take();

        let mut calls = self
            .opened_calls
            .lock()
            .map_err(|_| RuntimeError::JournalPoisoned)?;
        calls.push((gate, opened_at_ms, requester, seq));

        if let Some(err) = pending_err {
            return Err(err);
        }
        Ok(())
    }

    fn probe(&self) -> RuntimeResult<()> {
        Ok(())
    }
}

fn digest(byte: u8) -> GateDigest {
    GateDigest::from_bytes([byte; 32])
}

fn role() -> Result<ApproverRole, proptest::test_runner::TestCaseError> {
    ApproverRole::new("deploy-approver".to_string())
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected a value"))
}

fn person(value: &str) -> Result<ApproverId, proptest::test_runner::TestCaseError> {
    ApproverId::new(value.to_string())
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected a value"))
}

fn test_gate(run: RunId, id: u64) -> Result<ManualGate, proptest::test_runner::TestCaseError> {
    Ok(ManualGate {
        id: GateId::new(id),
        run,
        action: ActionId::new(9),
        risk: RiskClass::High,
        compensatable: false,
        required_role: role()?,
        separation_of_duties: SeparationOfDuties::DistinctFromRequester,
        evidence_bundle_digest: digest(1),
        prompt_digest: digest(2),
        timeout_ms: 1_000,
        escalation_policy_digest: digest(3),
        break_glass_allowed: true,
        approval_reason_required: true,
    })
}

fn test_input(
    id: u64,
    decision: GateDecision,
) -> Result<GateDecisionInput, proptest::test_runner::TestCaseError> {
    Ok(GateDecisionInput {
        gate: GateId::new(id),
        decision,
        approver: person("alice")?,
        approver_role: role()?,
        requester: person("bob")?,
        reason: Some("checked the rollout plan".to_string()),
        evidence_shown: true,
        evidence_bundle_digest: digest(1),
        delegated_to: None,
        break_glass_justification: None,
        decided_at_ms: 500,
    })
}

fn chain_workflow() -> Option<CompiledWorkflow> {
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
    CompiledWorkflow::try_from_parts(parts).ok()
}

fn make_running_shard(
    run: RunId,
) -> Result<(Shard, Arc<RecordingJournal>), proptest::test_runner::TestCaseError> {
    make_running_shard_with_config(run, small_config())
}

fn make_running_shard_with_config(
    run: RunId,
    config: ShardConfig,
) -> Result<(Shard, Arc<RecordingJournal>), proptest::test_runner::TestCaseError> {
    let journal = RecordingJournal::shared();
    let mut shard = Shard::new_with_journal(config, journal.clone())?;
    let workflow = require_workflow("chain", chain_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
        run,
        workflow,
        caps: CapabilitySet::empty(),
        action_contracts: Box::from([]),
        inputs: Box::from([]),
    })?;
    shard.tick()?;
    let state = shard
        .runtime_state_get(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run must have runtime state"))?;
    proptest::prop_assert_eq!(
        state,
        RuntimeState::Running,
        "chain run must stay Running after the first drive"
    );
    Ok((shard, journal))
}

fn make_suspended_shard(
    run: RunId,
) -> Result<(Shard, Arc<RecordingJournal>), proptest::test_runner::TestCaseError> {
    let journal = RecordingJournal::shared();
    let mut shard = Shard::new_with_journal(small_config(), journal.clone())?;
    let workflow = require_workflow("suspended", suspended_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
        run,
        workflow,
        caps: crate::shard::tests::test_fixtures::contract_capability_for(ActionId::new(0)),
        action_contracts: crate::shard::tests::test_fixtures::contracts_through(ActionId::new(0)),
        inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
    })?;
    shard.tick()?;
    let state = shard
        .runtime_state_get(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run must have runtime state"))?;
    proptest::prop_assert_eq!(
        state,
        RuntimeState::Resumable,
        "suspended run must be Resumable after the first drive"
    );
    Ok((shard, journal))
}

fn open_test_gate(shard: &mut Shard, run: RunId, id: u64) -> proptest::test_runner::TestCaseResult {
    shard.open_gate(test_gate(run, id)?, 0, person("bob")?)?;
    Ok(())
}

fn journal_bytes_written(shard: &Shard, run: RunId) -> Result<u64, Box<dyn std::error::Error>> {
    shard
        .run_state_get(run)
        .map(|state| state.journal_bytes_written)
        .ok_or("run state must exist".into())
}

#[test]
fn open_gate_suspends_running_run() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(92001);
    let (mut shard, _journal) = make_running_shard(run)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;

    open_test_gate(&mut shard, run, 7)?;

    proptest::prop_assert_eq!(
        shard.runtime_state_get(run),
        Some(RuntimeState::Resumable),
        "run must be suspended after the gate opens"
    );
    proptest::prop_assert_eq!(
        shard.open_gate_for(run),
        Some(GateId::new(7)),
        "open gate must be registered for the run"
    );
    Ok(())
}

#[test]
fn open_gate_count_tracks_per_run_gates() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(92100);
    let other = RunId::new(92101);
    let (mut shard, _journal) = make_running_shard(run)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;

    proptest::prop_assert_eq!(shard.open_gate_count(run), 0, "no gate is open yet");
    open_test_gate(&mut shard, run, 7)?;

    proptest::prop_assert_eq!(
        shard.open_gate_count(run),
        1,
        "one gate is open for the run"
    );
    proptest::prop_assert_eq!(
        shard.open_gate_count(other),
        0,
        "a gate for one run must not count for another run"
    );
    Ok(())
}

#[test]
fn drive_state_threads_registered_manual_gate_count() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(92102);
    let mut shard = Shard::new(small_config())?;
    shard.open_gates.insert(
        GateId::new(7),
        OpenGate {
            gate: test_gate(run, 7)?,
            opened_at_ms: 0,
            requester: person("bob")?,
            delegated_to: None,
        },
    );
    let workflow = require_workflow("ask", ask_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let digest = workflow.digest();
    let Some(mut state) = crate::shard::helpers::make_run_state(workflow, run) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "ask workflow must build a run state",
        ));
    };
    state.admission = Some(RunAdmission::with_budget(
        digest,
        run,
        CapabilitySet::empty(),
        RuntimePolicy::Relaxed,
        suspension_budget(1, 1),
    ));
    let mut evidence = EvidenceCollector::new();
    let result = shard.drive_state(run, &mut state, 100, &mut evidence);
    proptest::prop_assert!(
        matches!(
            result,
            Err(RuntimeEngineError::Core(EngineError::BudgetExceeded {
                budget: "open_gates",
                limit: 1,
            }))
        ),
        "assertion failed: {}",
        stringify!(matches!(
            result,
            Err(RuntimeEngineError::Core(EngineError::BudgetExceeded {
                budget: "open_gates",
                limit: 1,
            }))
        ))
    );
    Ok(())
}

#[test]
fn drive_state_without_registered_gate_suspends_on_ask() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(92103);
    let shard = Shard::new(small_config())?;
    let workflow = require_workflow("ask", ask_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let digest = workflow.digest();
    let Some(mut state) = crate::shard::helpers::make_run_state(workflow, run) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "ask workflow must build a run state",
        ));
    };
    state.admission = Some(RunAdmission::with_budget(
        digest,
        run,
        CapabilitySet::empty(),
        RuntimePolicy::Relaxed,
        suspension_budget(1, 1),
    ));
    let mut evidence = EvidenceCollector::new();
    let result = shard.drive_state(run, &mut state, 100, &mut evidence);
    proptest::prop_assert!(matches!(result, Ok(RuntimeSignal::AwaitingAsk)));
    Ok(())
}

#[test]
fn open_gate_journals_opened_event_before_suspension() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(92010);
    let (mut shard, journal) = make_running_shard(run)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;

    let seq_before = shard.journal_sequence_for(run);
    let bytes_before = journal_bytes_written(&shard, run)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let gate = test_gate(run, 7)?;

    shard.open_gate(gate.clone(), 100, person("bob")?)?;

    proptest::prop_assert_eq!(
        journal.opened_calls()?,
        vec![(gate.clone(), 100, person("bob")?, seq_before)],
        "opening must be journaled exactly once at the pre-open sequence"
    );
    proptest::prop_assert_eq!(
        shard.journal_sequence_for(run).get(),
        seq_before.get() + 1,
        "sequence must advance by one for the opened event"
    );
    let event = vb_storage::JournalEvent::GateOpenedEvent {
        run,
        seq: seq_before,
        gate,
        opened_at_ms: 100,
        requester: person("bob")?,
    };
    let expected_bytes = u64::try_from(postcard::to_allocvec(&event)?.len())?;
    proptest::prop_assert_eq!(
        journal_bytes_written(&shard, run)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?,
        bytes_before + expected_bytes,
        "counter must grow by exactly the stored opened event bytes"
    );
    proptest::prop_assert_eq!(
        shard.runtime_state_get(run),
        Some(RuntimeState::Resumable),
        "run must be suspended after the journaled opening"
    );
    proptest::prop_assert_eq!(
        shard.open_gate_for(run),
        Some(GateId::new(7)),
        "open gate must be registered for the run"
    );
    Ok(())
}

#[test]
fn open_gate_journal_failure_leaves_run_running() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(92011);
    let (mut shard, journal) = make_running_shard(run)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;

    let seq_before = shard.journal_sequence_for(run);
    let bytes_before = journal_bytes_written(&shard, run)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    journal.set_strict_error(RuntimeError::UnsupportedOperation {
        operation: "test_gate_opened_failure",
    })?;

    let result = shard.open_gate(test_gate(run, 7)?, 100, person("bob")?);
    let err = result.err().ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail(
            "expected open_gate to propagate the journal error",
        )
    })?;
    match err {
        RuntimeError::UnsupportedOperation { operation } => {
            proptest::prop_assert_eq!(operation, "test_gate_opened_failure");
        }
        _ => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "wrong typed journal error propagated",
            ));
        }
    }

    proptest::prop_assert_eq!(
        shard.runtime_state_get(run),
        Some(RuntimeState::Running),
        "run must stay running when the opening cannot be journaled"
    );
    proptest::prop_assert_eq!(
        shard.open_gate_for(run),
        None,
        "no gate must be registered when the opening cannot be journaled"
    );
    proptest::prop_assert_eq!(
        journal_bytes_written(&shard, run)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?,
        bytes_before,
        "counter must not advance when the journal fails"
    );
    proptest::prop_assert_eq!(
        shard.journal_sequence_for(run),
        seq_before,
        "sequence must not advance when the journal fails"
    );
    Ok(())
}

#[test]
fn open_gate_rejects_duplicate_gate_id() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(92002);
    let (mut shard, _journal) = make_running_shard(run)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;

    open_test_gate(&mut shard, run, 7)?;
    let err = shard
        .open_gate(test_gate(run, 7)?, 0, person("bob")?)
        .err()
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail(
                "expected shard to reject a duplicate gate id",
            )
        })?;
    match err {
        RuntimeError::GateAlreadyOpen { gate } => {
            proptest::prop_assert_eq!(gate, GateId::new(7));
        }
        _ => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "wrong typed duplicate gate error",
            ));
        }
    }
    proptest::prop_assert_eq!(
        shard.runtime_state_get(run),
        Some(RuntimeState::Resumable),
        "run must stay suspended after the rejected duplicate"
    );
    Ok(())
}

#[test]
fn open_gate_rejects_missing_run() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(92003);
    let (mut shard, _journal) = make_running_shard(run)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;

    let err = shard
        .open_gate(test_gate(RunId::new(99999), 7)?, 0, person("bob")?)
        .err()
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail(
                "expected shard to reject a gate for a missing run",
            )
        })?;
    match err {
        RuntimeError::RunNotFound => {}
        _ => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "wrong typed missing run error",
            ));
        }
    }
    proptest::prop_assert_eq!(
        shard.open_gate_for(RunId::new(99999)),
        None,
        "no gate must be registered for the missing run"
    );
    Ok(())
}

#[test]
fn open_gate_rejects_suspended_run() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(92004);
    let (mut shard, _journal) = make_suspended_shard(run)?;

    let err = shard
        .open_gate(test_gate(run, 7)?, 0, person("bob")?)
        .err()
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail(
                "expected shard to reject a gate on a suspended run",
            )
        })?;
    match err {
        RuntimeError::GateRunNotSuspendable { run: err_run, .. } => {
            proptest::prop_assert_eq!(err_run, run);
        }
        _ => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "wrong typed suspended run error",
            ));
        }
    }
    proptest::prop_assert_eq!(
        shard.open_gate_for(run),
        None,
        "no gate must be registered for the suspended run"
    );
    Ok(())
}

#[test]
fn resume_blocked_while_gate_open() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(92005);
    let (mut shard, _journal) = make_running_shard(run)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;

    open_test_gate(&mut shard, run, 7)?;
    shard.enqueue(ShardCommand::Resume { run })?;
    let err = shard.tick().err().ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail(
            "expected the resume tick to fail while the gate is open",
        )
    })?;
    match err {
        RuntimeError::GateOpenBlocksResume { run: err_run, gate } => {
            proptest::prop_assert_eq!(err_run, run);
            proptest::prop_assert_eq!(gate, GateId::new(7));
        }
        _ => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "wrong typed blocked resume error",
            ));
        }
    }
    proptest::prop_assert_eq!(
        shard.runtime_state_get(run),
        Some(RuntimeState::Resumable),
        "run must stay suspended after the blocked resume"
    );
    proptest::prop_assert_eq!(
        shard.open_gate_for(run),
        Some(GateId::new(7)),
        "gate must stay open after the blocked resume"
    );
    Ok(())
}

#[test]
fn submit_approve_resumes_run() -> proptest::test_runner::TestCaseResult {
    let _clock = crate::shard::helpers::timer::install_wall_clock_millis_guard(500);
    let run = RunId::new(92006);
    let (mut shard, journal) = make_running_shard(run)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;

    open_test_gate(&mut shard, run, 7)?;
    let record = shard.submit_gate_decision(run, test_input(7, GateDecision::Approve)?)?;

    proptest::prop_assert_eq!(record.outcome, GateOutcome::Approved);
    proptest::prop_assert_eq!(
        record.receipt.as_ref().map(|receipt| receipt.run),
        Some(run),
        "approval must carry a receipt"
    );
    proptest::prop_assert!(record.is_structurally_valid());
    proptest::prop_assert_eq!(
        shard.open_gate_for(run),
        None,
        "gate must close on approval"
    );
    proptest::prop_assert_eq!(
        shard.runtime_state_get(run),
        Some(RuntimeState::Running),
        "run must resume after approval"
    );
    let calls = journal.strict_calls()?;
    proptest::prop_assert_eq!(
        calls.len(),
        1,
        "approval must journal exactly one decision event"
    );
    proptest::prop_assert_eq!(
        &calls[0].0,
        &record,
        "journaled record must match the returned record"
    );
    Ok(())
}

#[test]
fn submit_more_evidence_keeps_gate_open() -> proptest::test_runner::TestCaseResult {
    let _clock = crate::shard::helpers::timer::install_wall_clock_millis_guard(500);
    let run = RunId::new(92008);
    let (mut shard, journal) = make_running_shard(run)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;

    open_test_gate(&mut shard, run, 7)?;
    let record =
        shard.submit_gate_decision(run, test_input(7, GateDecision::RequestMoreEvidence)?)?;

    proptest::prop_assert_eq!(record.outcome, GateOutcome::MoreEvidenceRequested);
    proptest::prop_assert_eq!(record.receipt.as_ref(), None);
    proptest::prop_assert_eq!(
        shard.open_gate_for(run),
        Some(GateId::new(7)),
        "gate must stay open after a more-evidence request"
    );
    proptest::prop_assert_eq!(
        shard.runtime_state_get(run),
        Some(RuntimeState::Resumable),
        "run must stay suspended after a more-evidence request"
    );
    proptest::prop_assert_eq!(
        journal.strict_calls()?.len(),
        1,
        "more-evidence request must still journal its decision"
    );
    Ok(())
}

#[test]
fn submit_delegate_restricts_next_approver() -> proptest::test_runner::TestCaseResult {
    let _clock = crate::shard::helpers::timer::install_wall_clock_millis_guard(500);
    let run = RunId::new(92009);
    let (mut shard, _journal) = make_running_shard(run)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;

    open_test_gate(&mut shard, run, 7)?;
    let mut delegate = test_input(7, GateDecision::Delegate)?;
    delegate.delegated_to = Some(person("carol")?);
    let record = shard.submit_gate_decision(run, delegate)?;
    proptest::prop_assert_eq!(record.outcome, GateOutcome::Delegated);
    proptest::prop_assert_eq!(record.delegated_to, Some(person("carol")?));
    proptest::prop_assert_eq!(
        shard.open_gate_for(run),
        Some(GateId::new(7)),
        "gate must stay open after delegation"
    );

    let err = shard
        .submit_gate_decision(run, test_input(7, GateDecision::Approve)?)
        .err()
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail(
                "expected the original approver to be rejected after delegation",
            )
        })?;
    match err {
        RuntimeError::GateWrongDelegate {
            gate,
            expected,
            actual,
        } => {
            proptest::prop_assert_eq!(gate, GateId::new(7));
            proptest::prop_assert_eq!(expected, person("carol")?);
            proptest::prop_assert_eq!(actual, person("alice")?);
        }
        _ => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "wrong typed delegate error",
            ));
        }
    }

    let mut carol = test_input(7, GateDecision::Approve)?;
    carol.approver = person("carol")?;
    let record = shard.submit_gate_decision(run, carol)?;
    proptest::prop_assert_eq!(record.outcome, GateOutcome::Approved);
    proptest::prop_assert_eq!(
        shard.open_gate_for(run),
        None,
        "gate must close after the delegate approves"
    );
    proptest::prop_assert_eq!(
        shard.runtime_state_get(run),
        Some(RuntimeState::Running),
        "run must resume after the delegate approves"
    );
    Ok(())
}

#[test]
fn submit_unknown_gate_rejected() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(92010);
    let (mut shard, _journal) = make_running_shard(run)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;

    let err = shard
        .submit_gate_decision(run, test_input(7, GateDecision::Approve)?)
        .err()
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail(
                "expected a decision for an unknown gate to be rejected",
            )
        })?;
    match err {
        RuntimeError::GateNotOpen { gate } => {
            proptest::prop_assert_eq!(gate, GateId::new(7));
        }
        _ => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "wrong typed unknown gate error",
            ));
        }
    }
    proptest::prop_assert_eq!(
        shard.runtime_state_get(run),
        Some(RuntimeState::Running),
        "run must keep running after a rejected unknown-gate decision"
    );
    Ok(())
}

#[test]
fn submit_wrong_role_rejected_gate_stays_open() -> proptest::test_runner::TestCaseResult {
    let _clock = crate::shard::helpers::timer::install_wall_clock_millis_guard(500);
    let run = RunId::new(92011);
    let (mut shard, journal) = make_running_shard(run)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;

    open_test_gate(&mut shard, run, 7)?;
    let bytes_before = journal_bytes_written(&shard, run)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let mut bad = test_input(7, GateDecision::Approve)?;
    bad.approver_role = ApproverRole::new("viewer".to_string())
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected a value"))?;
    let err = shard.submit_gate_decision(run, bad).err().ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("expected a wrong-role decision to be rejected")
    })?;
    match err {
        RuntimeError::GateEvaluationFailed { source } => {
            proptest::prop_assert!(
                matches!(source, crate::manual_gate::GateError::WrongRole { .. }),
                "source must be the wrong-role evaluation error"
            );
        }
        _ => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "wrong typed evaluation error",
            ));
        }
    }
    proptest::prop_assert_eq!(
        shard.open_gate_for(run),
        Some(GateId::new(7)),
        "gate must stay open after a rejected decision"
    );
    proptest::prop_assert_eq!(
        shard.runtime_state_get(run),
        Some(RuntimeState::Resumable),
        "run must stay suspended after a rejected decision"
    );
    proptest::prop_assert_eq!(
        journal.strict_calls()?.len(),
        0,
        "rejected decision must not reach the journal"
    );
    proptest::prop_assert_eq!(
        journal_bytes_written(&shard, run)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?,
        bytes_before,
        "counter must not advance for a rejected decision"
    );
    Ok(())
}

#[test]
fn submit_after_deadline_rejected() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(92012);
    let (mut shard, _journal) = make_running_shard(run)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;

    open_test_gate(&mut shard, run, 7)?;
    let mut late = test_input(7, GateDecision::Approve)?;
    late.decided_at_ms = 1_001;
    let err = shard.submit_gate_decision(run, late).err().ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("expected a late decision to be rejected")
    })?;
    match err {
        RuntimeError::GateEvaluationFailed { source } => {
            proptest::prop_assert!(
                matches!(
                    source,
                    crate::manual_gate::GateError::DecisionAfterTimeout { .. }
                ),
                "source must be the after-timeout evaluation error"
            );
        }
        _ => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "wrong typed late decision error",
            ));
        }
    }
    proptest::prop_assert_eq!(
        shard.open_gate_for(run),
        Some(GateId::new(7)),
        "gate must stay open after a late decision"
    );
    Ok(())
}

#[test]
fn escalate_before_deadline_rejected() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(92014);
    let (mut shard, _journal) = make_running_shard(run)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;

    open_test_gate(&mut shard, run, 7)?;
    let err = shard
        .escalate_timed_out_gate(run, GateId::new(7), 1_000)
        .err()
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail(
                "expected escalation before the deadline to be rejected",
            )
        })?;
    match err {
        RuntimeError::GateEvaluationFailed { source } => {
            proptest::prop_assert_eq!(
                source,
                crate::manual_gate::GateError::NotTimedOut,
                "source must be the not-timed-out evaluation error"
            );
        }
        _ => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "wrong typed early escalation error",
            ));
        }
    }
    proptest::prop_assert_eq!(
        shard.open_gate_for(run),
        Some(GateId::new(7)),
        "gate must stay open after a rejected escalation"
    );
    proptest::prop_assert_eq!(
        shard.runtime_state_get(run),
        Some(RuntimeState::Resumable),
        "run must stay suspended after a rejected escalation"
    );
    Ok(())
}

#[test]
fn journal_failure_leaves_gate_open() -> proptest::test_runner::TestCaseResult {
    let _clock = crate::shard::helpers::timer::install_wall_clock_millis_guard(500);
    let run = RunId::new(92015);
    let (mut shard, journal) = make_running_shard(run)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;

    shard.seed_journal_sequence(run, vb_storage::EventSeq::new(5))?;
    open_test_gate(&mut shard, run, 7)?;
    let seq_after_open = shard.journal_sequence_for(run);
    let bytes_before = journal_bytes_written(&shard, run)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;

    journal.set_strict_error(RuntimeError::UnsupportedOperation {
        operation: "test_gate_journal_failure",
    })?;
    let err = shard
        .submit_gate_decision(run, test_input(7, GateDecision::Approve)?)
        .err()
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("expected the journal failure to propagate")
        })?;
    match err {
        RuntimeError::UnsupportedOperation { operation } => {
            proptest::prop_assert_eq!(operation, "test_gate_journal_failure");
        }
        _ => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "wrong typed journal error propagated",
            ));
        }
    }
    proptest::prop_assert_eq!(
        shard.open_gate_for(run),
        Some(GateId::new(7)),
        "gate must stay open when journaling fails"
    );
    proptest::prop_assert_eq!(
        shard.runtime_state_get(run),
        Some(RuntimeState::Resumable),
        "run must stay suspended when journaling fails"
    );
    proptest::prop_assert_eq!(
        journal_bytes_written(&shard, run)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?,
        bytes_before,
        "counter must not advance when journaling fails"
    );
    proptest::prop_assert_eq!(
        shard.journal_sequence_for(run),
        seq_after_open,
        "sequence must not advance past the opened event when journaling fails"
    );
    Ok(())
}

#[test]
fn submit_break_glass_approves_without_role() -> proptest::test_runner::TestCaseResult {
    let _clock = crate::shard::helpers::timer::install_wall_clock_millis_guard(500);
    let run = RunId::new(92016);
    let (mut shard, _journal) = make_running_shard(run)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;

    open_test_gate(&mut shard, run, 7)?;
    let mut input = test_input(7, GateDecision::BreakGlass)?;
    input.approver_role = ApproverRole::new("viewer".to_string())
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected a value"))?;
    input.break_glass_justification = Some("prod is down".to_string());
    let record = shard.submit_gate_decision(run, input)?;

    proptest::prop_assert_eq!(record.outcome, GateOutcome::BreakGlassApproved);
    proptest::prop_assert!(record.break_glass);
    proptest::prop_assert_eq!(
        record.receipt.as_ref().map(|receipt| receipt.run),
        Some(run),
        "break-glass must carry a receipt"
    );
    proptest::prop_assert_eq!(
        shard.open_gate_for(run),
        None,
        "gate must close on break-glass approval"
    );
    proptest::prop_assert_eq!(
        shard.runtime_state_get(run),
        Some(RuntimeState::Running),
        "run must resume after break-glass approval"
    );
    Ok(())
}

#[test]
fn command_queue_flow_opens_and_decides_gate() -> proptest::test_runner::TestCaseResult {
    let _clock = crate::shard::helpers::timer::install_wall_clock_millis_guard(500);
    let run = RunId::new(92017);
    let (mut shard, journal) = make_running_shard(run)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;

    shard.enqueue(ShardCommand::OpenGate {
        gate: test_gate(run, 7)?,
        opened_at_ms: 0,
        requester: person("bob")?,
    })?;
    proptest::prop_assert!(shard.tick()?, "open-gate tick must continue");
    proptest::prop_assert_eq!(
        shard.runtime_state_get(run),
        Some(RuntimeState::Resumable),
        "run must be suspended after the open-gate command"
    );

    shard.enqueue(ShardCommand::SubmitGateDecision {
        run,
        input: test_input(7, GateDecision::Approve)?,
    })?;
    proptest::prop_assert!(shard.tick()?, "submit-decision tick must continue");
    proptest::prop_assert_eq!(
        shard.open_gate_for(run),
        None,
        "gate must close after the submit-decision command"
    );
    proptest::prop_assert_eq!(
        shard.runtime_state_get(run),
        Some(RuntimeState::Running),
        "run must resume after the submit-decision command"
    );
    let calls = journal.strict_calls()?;
    proptest::prop_assert_eq!(
        calls.len(),
        1,
        "command flow must journal exactly one decision event"
    );
    proptest::prop_assert_eq!(
        calls[0].0.outcome,
        GateOutcome::Approved,
        "journaled outcome must be approval"
    );
    Ok(())
}

#[test]
fn gate_decision_commands_carry_their_run() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(92018);
    proptest::prop_assert_eq!(
        ShardCommand::SubmitGateDecision {
            run,
            input: test_input(7, GateDecision::Approve)?,
        }
        .run_id(),
        Some(run),
        "a gate decision must resolve to its run for per-run queue accounting"
    );
    proptest::prop_assert_eq!(
        ShardCommand::EscalateGate {
            run,
            gate: GateId::new(7),
            now_ms: 2_000,
        }
        .run_id(),
        Some(run),
        "a gate escalation must resolve to its run for per-run queue accounting"
    );
    Ok(())
}

#[test]
fn submit_gate_decision_counts_against_per_run_queue_depth() -> proptest::test_runner::TestCaseResult
{
    let run = RunId::new(92019);
    let config = ShardConfig {
        command_queue_capacity: 4096,
        ..small_config()
    };
    let (mut shard, _journal) = make_running_shard_with_config(run, config)?;
    let workflow = require_workflow("chain", chain_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let limit = vb_core::budget::AggregateResourceBudget::from_workflow(&workflow)?.max_queue_depth;

    open_test_gate(&mut shard, run, 7)?;
    proptest::prop_assert_eq!(
        shard.command_queue_pending_for(run),
        0,
        "no command may be pending before the queue is filled"
    );
    let mut filled = 0u32;
    while filled < limit - 1 {
        shard.enqueue(ShardCommand::Inspect {
            run,
            correlation: u64::from(filled),
        })?;
        filled += 1;
    }
    proptest::prop_assert_eq!(
        shard.command_queue_pending_for(run),
        limit - 1,
        "fill must leave exactly one free slot"
    );
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitGateDecision {
            run,
            input: test_input(7, GateDecision::Approve)?,
        }),
        Ok(()),
        "one decision must fit in the last free queue slot"
    );
    proptest::prop_assert_eq!(
        shard.command_queue_pending_for(run),
        limit,
        "decision must count against the run's pending depth"
    );
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitGateDecision {
            run,
            input: test_input(7, GateDecision::Approve)?,
        }),
        Err(RuntimeError::PerRunQueueDepthExceeded {
            run,
            pending: limit,
            limit,
        }),
        "a second decision past the admitted depth must be rejected"
    );
    proptest::prop_assert_eq!(
        shard.command_queue_pending_for(run),
        limit,
        "rejected decision must not occupy a queue slot"
    );
    Ok(())
}

#[test]
fn escalate_gate_counts_against_per_run_queue_depth() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(92020);
    let config = ShardConfig {
        command_queue_capacity: 4096,
        ..small_config()
    };
    let (mut shard, _journal) = make_running_shard_with_config(run, config)?;
    let workflow = require_workflow("chain", chain_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let limit = vb_core::budget::AggregateResourceBudget::from_workflow(&workflow)?.max_queue_depth;

    open_test_gate(&mut shard, run, 7)?;
    let mut filled = 0u32;
    while filled < limit - 1 {
        shard.enqueue(ShardCommand::Inspect {
            run,
            correlation: u64::from(filled),
        })?;
        filled += 1;
    }
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::EscalateGate {
            run,
            gate: GateId::new(7),
            now_ms: 2_000,
        }),
        Ok(()),
        "one escalation must fit in the last free queue slot"
    );
    proptest::prop_assert_eq!(
        shard.command_queue_pending_for(run),
        limit,
        "escalation must count against the run's pending depth"
    );
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::EscalateGate {
            run,
            gate: GateId::new(7),
            now_ms: 2_000,
        }),
        Err(RuntimeError::PerRunQueueDepthExceeded {
            run,
            pending: limit,
            limit,
        }),
        "a second escalation past the admitted depth must be rejected"
    );
    Ok(())
}

#[test]
fn submit_gate_decision_rejects_run_mismatch() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(92021);
    let other = RunId::new(92022);
    let (mut shard, _journal) = make_running_shard(run)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;

    open_test_gate(&mut shard, run, 7)?;
    proptest::prop_assert_eq!(
        shard.submit_gate_decision(other, test_input(7, GateDecision::Approve)?),
        Err(RuntimeError::GateRunMismatch {
            gate: GateId::new(7),
            expected: run,
            actual: other,
        }),
        "a decision naming another run must be rejected with the typed mismatch"
    );
    proptest::prop_assert_eq!(
        shard.open_gate_for(run),
        Some(GateId::new(7)),
        "gate must stay open after a rejected mismatched decision"
    );
    Ok(())
}

#[test]
fn escalate_gate_rejects_run_mismatch() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(92023);
    let other = RunId::new(92024);
    let (mut shard, _journal) = make_running_shard(run)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;

    open_test_gate(&mut shard, run, 7)?;
    proptest::prop_assert_eq!(
        shard.escalate_timed_out_gate(other, GateId::new(7), 2_000),
        Err(RuntimeError::GateRunMismatch {
            gate: GateId::new(7),
            expected: run,
            actual: other,
        }),
        "an escalation naming another run must be rejected with the typed mismatch"
    );
    proptest::prop_assert_eq!(
        shard.open_gate_for(run),
        Some(GateId::new(7)),
        "gate must stay open after a rejected mismatched escalation"
    );
    Ok(())
}

#[test]
fn validate_open_gate_decision_accepts_open_gate() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(92025);
    let (mut shard, _journal) = make_running_shard(run)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;

    open_test_gate(&mut shard, run, 7)?;
    proptest::prop_assert_eq!(
        shard.validate_open_gate_decision(run, &test_input(7, GateDecision::Approve)?),
        Ok(()),
        "an open gate must accept a decision for its own run"
    );
    Ok(())
}

#[test]
fn validate_open_gate_decision_rejects_closed_gate() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(92026);
    let (shard, _journal) = make_running_shard(run)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;

    proptest::prop_assert_eq!(
        shard.validate_open_gate_decision(run, &test_input(7, GateDecision::Approve)?),
        Err(RuntimeError::GateNotOpen {
            gate: GateId::new(7)
        }),
        "a decision for a gate that was never opened must be rejected"
    );
    Ok(())
}

#[test]
fn validate_open_gate_decision_rejects_run_mismatch() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(92027);
    let other = RunId::new(92028);
    let (mut shard, _journal) = make_running_shard(run)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;

    open_test_gate(&mut shard, run, 7)?;
    proptest::prop_assert_eq!(
        shard.validate_open_gate_decision(other, &test_input(7, GateDecision::Approve)?),
        Err(RuntimeError::GateRunMismatch {
            gate: GateId::new(7),
            expected: run,
            actual: other,
        }),
        "a decision naming another run must be rejected with the typed mismatch"
    );
    proptest::prop_assert_eq!(
        shard.open_gate_for(run),
        Some(GateId::new(7)),
        "gate must stay open after a rejected mismatched decision"
    );
    Ok(())
}

#[test]
fn terminal_finish_and_fail_retire_open_manual_gates() -> proptest::test_runner::TestCaseResult {
    for fail in [false, true] {
        let run = RunId::new(if fail { 92_029 } else { 92_030 });
        let (mut shard, _journal) = make_running_shard(run)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
        open_test_gate(&mut shard, run, 7)?;
        proptest::prop_assert_eq!(shard.open_gate_for(run), Some(GateId::new(7)));

        let state = shard.take_run_state(run)?;
        if fail {
            shard.fail_run_state_after_journaled(run, state)?;
        } else {
            shard.finish_run_after_journaled(run, state)?;
        }

        proptest::prop_assert_eq!(shard.open_gate_for(run), None);
        proptest::prop_assert_eq!(shard.open_gate_count(run), 0);
    }
    Ok(())
}

/// The tail of every failed gate run: RunFailed at `failed_seq`, then the
/// checkpoint that names it as the event before.
fn assert_failure_tail(
    events: &[RuntimeJournalEvent],
    run: RunId,
    attempt: u16,
    failed_seq: u64,
) -> proptest::test_runner::TestCaseResult {
    let [
        failed,
        RuntimeJournalEvent::RetryCheckpoint {
            run: owner,
            attempt: next,
            payload_digest,
            payload,
            ..
        },
    ] = events
    else {
        return Err(proptest::test_runner::TestCaseError::fail(format!(
            "expected RunFailed and its checkpoint, got {events:?}"
        )));
    };
    proptest::prop_assert_eq!(failed, &RuntimeJournalEvent::RunFailed { run, attempt });
    proptest::prop_assert_eq!((*owner, *next), (run, attempt + 1));
    proptest::prop_assert_eq!(*payload_digest, *blake3::hash(payload).as_bytes());
    let checkpoint = crate::run_checkpoint::decode_checkpoint_payload(payload)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    proptest::prop_assert_eq!(checkpoint.prior_seq, failed_seq);
    Ok(())
}

#[test]
fn legacy_decision_over_journal_budget_is_refused_and_gate_stays_open()
-> proptest::test_runner::TestCaseResult {
    let _clock = crate::shard::helpers::timer::install_wall_clock_millis_guard(500);
    let run = RunId::new(92090);
    let (mut shard, journal) = make_running_shard(run)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    open_test_gate(&mut shard, run, 7)?;
    let written = shard
        .run_state_get(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run state"))?
        .journal_bytes_written;
    let state = shard
        .run_state_get_mut(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run state"))?;
    let admission = state
        .admission
        .take()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run admission"))?;
    state.admission = Some(admission.with_attached_budget(super::journal_bytes_budget(written)));
    let input = test_input(7, GateDecision::Approve)?;
    proptest::prop_assert_eq!(
        shard.submit_gate_decision(run, input).err(),
        Some(RuntimeError::GateJournalBudgetExceeded {
            gate: GateId::new(7)
        })
    );
    proptest::prop_assert_eq!(shard.open_gate_for(run), Some(GateId::new(7)));
    proptest::prop_assert!(journal.strict_calls()?.is_empty());
    Ok(())
}

#[test]
fn legacy_decision_timestamp_after_clock_is_refused_and_gate_stays_open()
-> proptest::test_runner::TestCaseResult {
    let _clock = crate::shard::helpers::timer::install_wall_clock_millis_guard(500);
    let run = RunId::new(92091);
    let (mut shard, _journal) = make_running_shard(run)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    open_test_gate(&mut shard, run, 7)?;
    let mut future = test_input(7, GateDecision::Approve)?;
    future.decided_at_ms = 700;
    proptest::prop_assert_eq!(
        shard.submit_gate_decision(run, future).err(),
        Some(RuntimeError::GateEvaluationFailed {
            source: crate::manual_gate::GateError::TimestampFromFuture {
                timestamp_ms: 700,
                clock_ms: 500,
            },
        })
    );
    proptest::prop_assert_eq!(shard.open_gate_for(run), Some(GateId::new(7)));
    Ok(())
}

#[test]
fn legacy_decision_processed_after_deadline_is_refused_even_when_decided_in_window()
-> proptest::test_runner::TestCaseResult {
    let _clock = crate::shard::helpers::timer::install_wall_clock_millis_guard(2_000);
    let run = RunId::new(92092);
    let (mut shard, _journal) = make_running_shard(run)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    open_test_gate(&mut shard, run, 7)?;
    let input = test_input(7, GateDecision::Approve)?;
    proptest::prop_assert_eq!(
        shard.submit_gate_decision(run, input).err(),
        Some(RuntimeError::GateEvaluationFailed {
            source: crate::manual_gate::GateError::DecisionAfterTimeout {
                deadline_ms: 1_000,
                decided_at_ms: 2_000,
            },
        })
    );
    proptest::prop_assert_eq!(shard.open_gate_for(run), Some(GateId::new(7)));
    Ok(())
}
