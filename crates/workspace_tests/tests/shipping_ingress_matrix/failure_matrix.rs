#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::{ensure, try_assert_eq, try_assert_ne};

use vb_core::value::Taint;
use vb_core::{
    AggregateResourceBudget, CapabilitySet, CompiledWorkflow, RunId, RuntimePolicy, SlotIdx,
    SlotValue, StepIdx,
};
use vb_runtime::shard::ShardConfig;
use vb_storage::inputs::compute_input_digest;
use vb_storage::slot_extra::encode_slot_written_extra;
use vb_storage::{EventSeq, JournalEvent, RunInputBinding, RunPolicyPin};

use super::support::{
    Durability, TestResult, compile, events, open_runtime, open_runtime_with_config,
    persist_artifact,
};

const HEADER: &str = "version: velvet-ballistics/v1\nname: shipping_failure\nwhen: {manual: {}}\n";

fn current_admission_prefix(
    run: RunId,
    workflow: &CompiledWorkflow,
    artifact: &vb_storage::admission::AcceptedArtifact,
    artifact_digest: vb_core::WorkflowDigest,
) -> TestResult<[JournalEvent; 4]> {
    let started_millis = u64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis(),
    )?;
    Ok([
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: workflow.digest(),
        },
        JournalEvent::RunAdmissionBudget {
            run,
            seq: EventSeq::new(1),
            artifact_digest,
            input_digest: RunInputBinding::Digest(compute_input_digest(&[])?),
            policy_pin: RunPolicyPin::Pinned(artifact.policy_digest),
            granted_capabilities: CapabilitySet::empty(),
            policy: RuntimePolicy::Strict,
            budget: AggregateResourceBudget::from_workflow(workflow)?,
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

fn wait_source() -> String {
    format!(
        "{HEADER}steps:\n  - id: seed\n    set: {{output: seed, value: '42'}}\n  - id: deadline\n    set: {{output: delay, value: '60000'}}\n  - id: gate\n    wait: {{timeout: '$step.deadline'}}\n  - id: done\n    finish: {{result: '$step.seed'}}\n"
    )
}

fn finish_source() -> String {
    format!(
        "{HEADER}steps:\n  - id: seed\n    set: {{output: seed, value: '42'}}\n  - id: done\n    finish: {{result: '$step.seed'}}\n"
    )
}

#[test]
fn queue_full_rejects_second_submit_and_preserves_first() -> TestResult {
    let workflow = compile(&wait_source())?;
    let dir = tempfile::tempdir()?;
    let config = ShardConfig {
        command_queue_capacity: 1,
        policy: RuntimePolicy::Strict,
        ..ShardConfig::default()
    };
    let mut open = open_runtime_with_config(dir.path(), config, Durability::Strict)?;
    persist_artifact(&open.journal, &workflow, RuntimePolicy::Strict, &[])?;
    open.runtime
        .submit_compiled(RunId::new(201), workflow.clone())?;
    let error = match open.runtime.submit_compiled(RunId::new(202), workflow) {
        Err(error) => error,
        Ok(()) => return Err("second submit must overflow the command queue".into()),
    };
    try_assert_eq!(error, vb_runtime::RuntimeError::QueueFull)?;
    ensure!(matches!(
        open.runtime.snapshot_run(RunId::new(202), 0)?,
        vb_runtime::shard::InspectResponse::NotFound { .. }
    ))?;
    open.runtime.tick_all()?;
    ensure!(matches!(
        open.runtime.snapshot_run(RunId::new(201), 0)?,
        vb_runtime::shard::InspectResponse::Found(_)
    ))?;
    try_assert_eq!(events(&open.journal, RunId::new(202))?, Vec::new())?;
    Ok(())
}

#[test]
fn duplicate_submit_is_rejected_by_the_owning_shard() -> TestResult {
    let workflow = compile(&wait_source())?;
    let dir = tempfile::tempdir()?;
    let mut open = open_runtime(dir.path(), RuntimePolicy::Strict, Durability::Strict)?;
    persist_artifact(&open.journal, &workflow, RuntimePolicy::Strict, &[])?;
    let run = RunId::new(203);
    open.runtime.submit_compiled(run, workflow.clone())?;
    open.runtime.submit_compiled(run, workflow)?;
    ensure!(open.runtime.tick_all()?)?;
    let error = match open.runtime.tick_all() {
        Err(error) => error,
        Ok(_) => return Err("duplicate submit must be rejected".into()),
    };
    try_assert_eq!(error, vb_runtime::RuntimeError::RunAlreadyExists)?;
    let durable = events(&open.journal, run)?;
    try_assert_eq!(
        super::support::count_where(&durable, |event| matches!(
            event,
            JournalEvent::RunAccepted { run: actual, .. } if *actual == run
        )),
        1
    )?;
    Ok(())
}

#[test]
fn recovery_rejects_mismatched_workflow_digest_without_mutation() -> TestResult {
    let accepted = compile(&finish_source())?;
    let mismatched = compile(&wait_source())?;
    try_assert_ne!(accepted.digest(), mismatched.digest())?;
    let dir = tempfile::tempdir()?;
    let run = RunId::new(204);
    let open = open_runtime(dir.path(), RuntimePolicy::Strict, Durability::Strict)?;
    let artifact = persist_artifact(&open.journal, &accepted, RuntimePolicy::Strict, &[])?;
    let extra = encode_slot_written_extra(Taint::Clean, None)
        .map_err(|error| format!("slot extra encode failed: {error:?}"))?;
    let bytes = postcard::to_allocvec(&SlotValue::I64(1))?;
    let mut appended = current_admission_prefix(run, &accepted, &artifact, artifact.digest)?;
    *appended
        .first_mut()
        .ok_or("admission prefix must contain RunAccepted")? = JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(0),
        workflow: mismatched.digest(),
    };
    let suffix = [
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(4),
            step: StepIdx::ZERO,
            attempt: 1,
        },
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(5),
            slot: SlotIdx::ZERO,
            value: Some(bytes),
            extra: Some(extra),
            attempt: 1,
        },
    ];
    for event in appended.iter().chain(suffix.iter()) {
        open.journal.append_strict(event)?;
    }
    let before = events(&open.journal, run)?;
    let error = match open.runtime.recover_product(run) {
        Err(error) => error,
        Ok(_) => return Err("digest mismatch must fail closed".into()),
    };
    ensure!(
        matches!(
            &error,
            vb_runtime::RuntimeError::RecoveryCannotResume { reason }
                if reason == "workflow_digest_mismatch"
        ),
        "unexpected recovery error: {error:?}"
    )?;
    try_assert_eq!(events(&open.journal, run)?, before)?;
    try_assert_eq!(
        open.runtime.recover_and_resume(run),
        Err(vb_runtime::RuntimeError::RecoveryCannotResume {
            reason: String::from("workflow_digest_mismatch"),
        })
    )?;
    try_assert_eq!(events(&open.journal, run)?, before)?;
    Ok(())
}

#[test]
fn unknown_artifact_recovery_is_typed() -> TestResult {
    let workflow: CompiledWorkflow = compile(&finish_source())?;
    let dir = tempfile::tempdir()?;
    let run = RunId::new(205);
    let open = open_runtime(dir.path(), RuntimePolicy::Strict, Durability::Strict)?;
    let missing = vb_core::WorkflowDigest::from_bytes([0x5A; 32]);
    let artifact =
        vb_storage::admission::prepare_compiled_artifact(&workflow, RuntimePolicy::Strict, &[])?;
    let extra = encode_slot_written_extra(Taint::Clean, None)
        .map_err(|error| format!("slot extra encode failed: {error:?}"))?;
    let bytes = postcard::to_allocvec(&SlotValue::I64(1))?;
    let prefix = current_admission_prefix(run, &workflow, &artifact, missing)?;
    for event in prefix.into_iter().chain([JournalEvent::SlotWrittenEvent {
        run,
        seq: EventSeq::new(4),
        slot: SlotIdx::ZERO,
        value: Some(bytes),
        extra: Some(extra),
        attempt: 1,
    }]) {
        open.journal.append_strict(&event)?;
    }
    let error = match open.runtime.recover_product(run) {
        Err(error) => error,
        Ok(_) => return Err("missing artifact must fail closed".into()),
    };
    ensure!(
        matches!(
            &error,
            vb_runtime::RuntimeError::RecoveryCannotResume { reason }
                if reason == "artifact_missing"
        ),
        "unexpected recovery error: {error:?}"
    )?;
    Ok(())
}
