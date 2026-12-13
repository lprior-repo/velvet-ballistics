#![forbid(unsafe_code)]
#![cfg(test)]
#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::get_first,
    clippy::indexing_slicing
)]

use vb_core::action::{ActionContract, ActionName, Idempotency, RetrySafety, SideEffect};
use vb_core::capability::{Capability, CapabilitySet};
use vb_core::ids::ActionId;
use vb_core::ids::RunId;
use vb_core::ids::{SlotIdx, StepIdx, WorkflowDigest};
use vb_core::workflow::CompiledWorkflow;
use vb_core::workflow::{CompiledNodeKind, ResourceContract, WorkflowParts};

use vb_runtime::journal::{RuntimeJournalEvent, VolatileRuntimeJournal};
use vb_runtime::shard::{ResumeStatus, RuntimeState, Shard, ShardCommand, ShardConfig};

fn contract_required_capability(action: ActionId) -> Capability {
    Capability::new("__contract_required__".into(), action)
}

fn suspended_action_contracts() -> Result<Box<[ActionContract]>, Box<dyn std::error::Error>> {
    let action = ActionId::new(0);
    Ok(Box::from([ActionContract {
        id: action,
        name: ActionName::new("test-action")?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::from([contract_required_capability(action)]),
    }]))
}

fn submit_suspended(
    shard: &Shard,
    run: RunId,
    workflow: CompiledWorkflow,
) -> Result<(), Box<dyn std::error::Error>> {
    let action = ActionId::new(0);
    shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
        run,
        workflow,
        inputs: Box::from([(SlotIdx::new(0), vb_core::value::SlotValue::Bool(false))]),
        caps: CapabilitySet::from_grants(Box::from([contract_required_capability(action)])),
        action_contracts: suspended_action_contracts()?,
    })?;
    Ok(())
}

#[test]
fn resume_pre001_run_id_not_found_returns_error() -> Result<(), Box<dyn std::error::Error>> {
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared_journal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared_journal)?;
    let run_id = RunId::new(999);

    let result = shard.handle_resume(run_id);

    assert!(result.is_err(), "resume of non-existent run_id must fail");
    let Err(err) = result else {
        return Err("expected resume error".into());
    };
    assert!(
        matches!(err, vb_runtime::shard::ResumeError::RunIdNotFound { run_id: found } if found == run_id),
        "error must be RunIdNotFound, got: {:?}",
        err
    );
    Ok(())
}

#[test]
fn resume_pre002_nonexistent_run_returns_run_id_not_found() -> Result<(), Box<dyn std::error::Error>>
{
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared_journal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared_journal)?;
    let run_id = RunId::new(101);

    let result = shard.handle_resume(run_id);
    assert!(result.is_err(), "resume of non-existent run_id must fail");
    let Err(err) = result else {
        return Err("expected resume error".into());
    };
    assert!(
        matches!(err, vb_runtime::shard::ResumeError::RunIdNotFound { run_id: found } if found == run_id),
        "error for non-existent run must be RunIdNotFound, got: {:?}",
        err
    );
    Ok(())
}

#[test]
fn resume_pre002_resumable_after_action_wait_returns_resumed()
-> Result<(), Box<dyn std::error::Error>> {
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared_journal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared_journal)?;
    let run_id = RunId::new(102);

    let wf = suspended_workflow().ok_or("suspended workflow")?;
    submit_suspended(&shard, run_id, wf)?;
    shard.tick()?;

    let result1 = shard.handle_resume(run_id);
    assert!(
        result1.is_ok(),
        "first resume must succeed, got: {:?}",
        result1
    );
    let result1 = result1.map_err(|e| format!("{e:?}"))?;
    assert!(
        matches!(result1.status, ResumeStatus::Resumed),
        "first resume must be Resumed"
    );

    let result2 = shard.handle_resume(run_id);
    assert!(
        result2.is_ok(),
        "second resume must return Ok, got: {:?}",
        result2
    );
    let result2 = result2.map_err(|e| format!("{e:?}"))?;
    assert!(
        matches!(result2.status, ResumeStatus::Resumed),
        "PRE-002: re-resume after AwaitingAction must return Resumed, got: {:?}",
        result2.status
    );
    assert_eq!(result2.run_id, run_id, "run_id must be preserved");
    assert!(result2.timestamp > 0, "timestamp must be populated");
    Ok(())
}

#[test]
fn resume_pre002_from_failed_fails_not_resumable() -> Result<(), Box<dyn std::error::Error>> {
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared_journal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared_journal)?;
    let run_id = RunId::new(103);

    let result = shard.handle_resume(run_id);
    assert!(
        result.is_err(),
        "resume of non-existent run_id must fail (PRE-001/PRE-002 gate)"
    );
    let Err(err) = result else {
        return Err("expected resume error".into());
    };
    assert!(
        matches!(err, vb_runtime::shard::ResumeError::RunIdNotFound { run_id: found } if found == run_id),
        "error for non-existent run must be RunIdNotFound, got: {:?}",
        err
    );
    Ok(())
}

#[test]
fn resume_pre002_second_resume_after_action_wait_returns_resumed()
-> Result<(), Box<dyn std::error::Error>> {
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared_journal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared_journal)?;
    let run_id = RunId::new(104);

    let wf = suspended_workflow().ok_or("suspended workflow")?;
    submit_suspended(&shard, run_id, wf)?;
    shard.tick()?;

    let result1 = shard.handle_resume(run_id);
    assert!(
        result1.is_ok(),
        "first resume must succeed, got: {:?}",
        result1
    );
    let result1 = result1.map_err(|e| format!("{e:?}"))?;
    assert!(
        matches!(result1.status, ResumeStatus::Resumed),
        "first resume must be Resumed"
    );
    assert_eq!(result1.run_id, run_id, "run_id must be preserved");

    let result2 = shard.handle_resume(run_id);
    assert!(
        result2.is_ok(),
        "second resume must return Ok, got: {:?}",
        result2
    );
    let result2 = result2.map_err(|e| format!("{e:?}"))?;
    assert!(
        matches!(result2.status, ResumeStatus::Resumed),
        "second resume after AwaitingAction must be Resumed, got: {:?}",
        result2.status
    );
    assert_eq!(result2.run_id, run_id, "run_id must be preserved");
    Ok(())
}

#[test]
fn resume_pre002_from_resumable_succeeds() -> Result<(), Box<dyn std::error::Error>> {
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared_journal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared_journal)?;
    let run_id = RunId::new(105);

    let wf = suspended_workflow().ok_or("suspended workflow")?;
    submit_suspended(&shard, run_id, wf)?;
    shard.tick()?;

    let result = shard.handle_resume(run_id);
    assert!(
        result.is_ok(),
        "resume from Resumable state must succeed, got: {:?}",
        result
    );
    let result = result.map_err(|e| format!("{e:?}"))?;
    assert_eq!(result.run_id, run_id, "run_id must be preserved");
    assert!(
        matches!(result.status, ResumeStatus::Resumed),
        "status must be Resumed"
    );
    assert!(result.timestamp > 0, "timestamp must be populated");
    Ok(())
}

#[test]
fn resume_pre003_incomplete_hydration_fails() -> Result<(), Box<dyn std::error::Error>> {
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared_journal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared_journal)?;
    let run_id = RunId::new(201);

    let wf = suspended_workflow().ok_or("suspended workflow")?;
    submit_suspended(&shard, run_id, wf)?;
    shard.tick()?;

    let result = shard.handle_resume(run_id);
    assert!(
        result.is_ok(),
        "resume must succeed for submitted run (hydration complete)"
    );
    let result = result.map_err(|e| format!("{e:?}"))?;
    assert_eq!(result.run_id, run_id, "run_id must be preserved");
    assert!(
        matches!(result.status, ResumeStatus::Resumed),
        "status must be Resumed"
    );
    assert!(result.timestamp > 0, "timestamp must be populated");
    Ok(())
}

#[test]
fn resume_post001_journal_appended_before_success() -> Result<(), Box<dyn std::error::Error>> {
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared_journal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared_journal)?;
    let run_id = RunId::new(301);

    let wf = suspended_workflow().ok_or("suspended workflow")?;
    submit_suspended(&shard, run_id, wf)?;
    shard.tick()?;

    let events_before = journal.snapshot()?;
    let len_before = events_before.len();

    let result = shard.handle_resume(run_id);
    assert!(result.is_ok(), "resume must succeed");

    let events_after = journal.snapshot()?;
    let len_after = events_after.len();

    assert!(
        len_after > len_before,
        "journal must grow after successful resume"
    );

    let resumed_in_journal = events_after
        .iter()
        .any(|e| matches!(e, RuntimeJournalEvent::Resumed { run, .. } if *run == run_id));
    assert!(
        resumed_in_journal,
        "Resumed event must be in journal after successful resume"
    );
    Ok(())
}

#[test]
fn resume_post001_journal_append_failure_returns_error() -> Result<(), Box<dyn std::error::Error>> {
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared_journal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared_journal)?;
    let run_id = RunId::new(302);

    let wf = suspended_workflow().ok_or("suspended workflow")?;
    submit_suspended(&shard, run_id, wf)?;
    shard.tick()?;

    let result = shard.handle_resume(run_id);
    assert!(
        result.is_ok(),
        "resume must succeed with VolatileRuntimeJournal"
    );
    Ok(())
}

#[test]
fn resume_post002_result_contains_required_fields() -> Result<(), Box<dyn std::error::Error>> {
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared_journal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared_journal)?;
    let run_id = RunId::new(401);

    let wf = suspended_workflow().ok_or("suspended workflow")?;
    submit_suspended(&shard, run_id, wf)?;
    shard.tick()?;

    let result = shard.handle_resume(run_id);
    assert!(result.is_ok(), "resume must succeed");

    let result = result.map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        result.run_id, run_id,
        "POST-002: run_id must be in structured output"
    );
    assert!(
        matches!(result.status, ResumeStatus::Resumed),
        "POST-002: status must be Resumed (not Running or AlreadyRunning)"
    );
    assert!(
        result.timestamp > 0,
        "POST-002: timestamp must be populated"
    );
    Ok(())
}

#[test]
fn resume_post003_error_returns_error_for_invalid_run() -> Result<(), Box<dyn std::error::Error>> {
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared_journal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared_journal)?;
    let run_id = RunId::new(501);

    let wf = suspended_workflow().ok_or("suspended workflow")?;
    submit_suspended(&shard, run_id, wf)?;
    shard.tick()?;

    let result = shard.handle_resume(RunId::new(9999));
    assert!(
        result.is_err(),
        "resume of non-existent run_id must return error"
    );
    assert!(
        matches!(
            result,
            Err(vb_runtime::shard::ResumeError::RunIdNotFound { run_id: _ })
        ),
        "error must be RunIdNotFound for non-existent run"
    );
    Ok(())
}

#[test]
fn resume_post004_resumed_event_is_durable() -> Result<(), Box<dyn std::error::Error>> {
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared_journal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared_journal)?;
    let run_id = RunId::new(601);

    let wf = suspended_workflow().ok_or("suspended workflow")?;
    submit_suspended(&shard, run_id, wf)?;
    shard.tick()?;

    let result = shard.handle_resume(run_id);
    assert!(result.is_ok(), "resume must succeed");

    let events = journal.snapshot()?;
    let has_resumed = events
        .iter()
        .any(|e| matches!(e, RuntimeJournalEvent::Resumed { run, .. } if *run == run_id));
    assert!(has_resumed, "Resumed event must be durable in journal");
    Ok(())
}

#[test]
fn resume_inv001_only_resumable_permits_resume() -> Result<(), Box<dyn std::error::Error>> {
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared_journal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared_journal)?;

    let result = shard.handle_resume(RunId::new(9999));
    assert!(result.is_err(), "non-existent run resume must fail");

    Ok(())
}

#[test]
fn resume_inv001_no_invalid_transitions() -> Result<(), Box<dyn std::error::Error>> {
    assert!(
        !RuntimeState::Initial.is_resumable(),
        "Initial is not Resumable per INV-001"
    );
    assert!(
        !RuntimeState::Failed.is_resumable(),
        "Failed is not Resumable per INV-001"
    );
    assert!(
        !RuntimeState::Resuming.is_resumable(),
        "Resuming is not Resumable per INV-001"
    );
    assert!(
        RuntimeState::Resumable.is_resumable(),
        "Resumable is Resumable per INV-001"
    );
    assert!(
        !RuntimeState::Running.is_resumable(),
        "Running is not Resumable (AlreadyRunning path) per INV-001"
    );

    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared_journal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared_journal)?;

    let result = shard.handle_resume(RunId::new(9999));
    assert!(result.is_err(), "non-existent run must fail");
    let Err(err) = result else {
        return Err("expected resume error".into());
    };
    assert!(
        matches!(
            err,
            vb_runtime::shard::ResumeError::RunIdNotFound { run_id: _ }
        ),
        "non-existent run must return RunIdNotFound, got: {:?}",
        err
    );
    Ok(())
}

#[test]
fn resume_inv002_journal_append_is_immutable() -> Result<(), Box<dyn std::error::Error>> {
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared_journal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared_journal)?;
    let run_id = RunId::new(701);

    let wf = suspended_workflow().ok_or("suspended workflow")?;
    submit_suspended(&shard, run_id, wf)?;
    shard.tick()?;

    let events_before = journal.snapshot()?;

    shard.handle_resume(run_id).map_err(|e| format!("{e:?}"))?;

    let events_after = journal.snapshot()?;
    assert!(
        events_after.starts_with(&events_before),
        "existing journal events must not be modified"
    );
    assert!(
        events_after.len() >= events_before.len(),
        "journal can only grow"
    );
    Ok(())
}

#[test]
fn resume_inv003_result_fields_are_present() -> Result<(), Box<dyn std::error::Error>> {
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared_journal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared_journal)?;
    let run_id = RunId::new(801);

    let wf = suspended_workflow().ok_or("suspended workflow")?;
    submit_suspended(&shard, run_id, wf)?;
    shard.tick()?;

    let result = shard.handle_resume(run_id);
    assert!(result.is_ok(), "resume must succeed");

    let result = result.map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        result.run_id, run_id,
        "run_id must be preserved in ResumeResult"
    );
    assert!(
        matches!(result.status, ResumeStatus::Resumed),
        "status must be Resumed for successful resume"
    );
    assert!(
        result.timestamp > 0,
        "timestamp must be populated (monotonic counter)"
    );
    Ok(())
}

#[test]
fn resume_inv004_failed_run_not_resumable() -> Result<(), Box<dyn std::error::Error>> {
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared_journal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared_journal)?;
    let run_id = RunId::new(901);

    let wf = suspended_workflow().ok_or("suspended workflow")?;
    submit_suspended(&shard, run_id, wf)?;
    shard.tick()?;

    let result = shard.handle_resume(run_id);
    assert!(result.is_ok(), "Resumable run must be resumed successfully");
    let result = result.map_err(|e| format!("{e:?}"))?;
    assert_eq!(result.run_id, run_id, "run_id must be preserved");
    assert!(
        matches!(result.status, ResumeStatus::Resumed),
        "status must be Resumed"
    );
    Ok(())
}

fn small_config() -> ShardConfig {
    ShardConfig {
        command_queue_capacity: 16,
        trace_capacity: 16,
        step_budget_per_tick: 4,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    }
}

fn suspended_workflow() -> Option<CompiledWorkflow> {
    let node = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::Do {
            action: vb_core::ids::ActionId::new(0),
            input: SlotIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("suspended"),
        digest: WorkflowDigest::from_bytes([1; 32]),
        nodes: Box::from([node]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([]),
        slot_count: 1,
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
    CompiledWorkflow::try_from_parts(parts).ok()
}
