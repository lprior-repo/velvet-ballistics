#![forbid(unsafe_code)]

#[cfg(test)]
#[macro_use]
#[path = "support/test_assertions.rs"]
mod test_assertions;

#[path = "support/journal_guard.rs"]
mod journal_guard;

use std::num::NonZeroUsize;
use std::process::Output;
use std::sync::Arc;

use vb_core::action::{
    ActionContract, ActionFailure, ActionFailureCode, ActionName, ActionTicket, Idempotency,
    RetryPolicy, RetrySafety, SideEffect,
};
use vb_core::capability::CapabilitySet;
use vb_core::ids::{ActionId, RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::policy::RuntimePolicy;
use vb_core::value::SlotValue;
use vb_core::workflow::{
    CompiledNodeKind, CompiledWorkflow, ResourceContract, WorkflowParts, node,
};
use vb_runtime::journal::StorageRuntimeJournal;
use vb_runtime::runtime::Runtime;
use vb_runtime::shard::ShardConfig;
use vb_storage::{FjallJournal, JournalEvent};

fn shard_count() -> Result<NonZeroUsize, String> {
    NonZeroUsize::new(1).ok_or_else(|| "shard count must be non-zero".to_string())
}

fn canonical_workflow_digest(parts: &WorkflowParts) -> Result<WorkflowDigest, String> {
    let mut canonical = parts.clone();
    canonical.digest = WorkflowDigest::from_bytes([0u8; 32]);
    let bytes =
        postcard::to_allocvec(&canonical).map_err(|e| format!("workflow encode failed: {e}"))?;
    Ok(WorkflowDigest::from_bytes(*blake3::hash(&bytes).as_bytes()))
}

fn action_workflow(max_attempts: u16) -> Result<CompiledWorkflow, String> {
    let mut do_node = node(
        StepIdx::ZERO,
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::ZERO,
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(1)),
    );
    if max_attempts > 1 {
        do_node.retry = Some(vb_core::workflow::CompiledRetryPolicy {
            max_attempts,
            delay_ms: 0,
        });
    }
    let finish = node(
        StepIdx::new(1),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(1),
        },
        None,
        None,
    );
    let mut parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("cli-retry-action"),
        digest: WorkflowDigest::from_bytes([0u8; 32]),
        nodes: Box::from([do_node, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([]),
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([vb_core::CompiledInputSlot {
            slot: SlotIdx::ZERO,
            kind: vb_core::InputSlotKind::I64,
            constraint: vb_core::CompiledInputConstraint::required(),
        }]),
    };
    parts.digest = canonical_workflow_digest(&parts)?;
    CompiledWorkflow::try_from_parts(parts).map_err(|e| format!("workflow invalid: {e:?}"))
}

fn completed_workflow() -> Result<CompiledWorkflow, String> {
    let set = node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: vb_core::ids::ConstIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(1)),
    );
    let finish = node(
        StepIdx::new(1),
        CompiledNodeKind::Finish {
            result: SlotIdx::ZERO,
        },
        None,
        None,
    );
    let mut parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("cli-retry-completed"),
        digest: WorkflowDigest::from_bytes([0u8; 32]),
        nodes: Box::from([set, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([vb_core::value::ConstValue::I64(1)]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([]),
    };
    parts.digest = canonical_workflow_digest(&parts)?;
    CompiledWorkflow::try_from_parts(parts).map_err(|e| format!("workflow invalid: {e:?}"))
}

fn action_contract() -> Result<ActionContract, String> {
    Ok(ActionContract {
        id: ActionId::new(0),
        name: ActionName::new("test-action").map_err(|e| e.to_string())?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::from([]),
    })
}

fn non_retryable_failure() -> ActionFailure {
    ActionFailure {
        code: ActionFailureCode::Rejected,
        retry_policy: RetryPolicy::NonRetryable,
        taint: vb_core::value::Taint::Clean,
        detail: None,
        encoded_len: 0,
    }
}

fn pending_ticket(runtime: &Runtime, run: RunId) -> Result<ActionTicket, String> {
    runtime
        .lookup_pending_action_ticket(run, u64::from(StepIdx::ZERO.get()))
        .ok_or_else(|| format!("run {run:?} has no pending action ticket"))
}

fn produce_failed_run(path: &std::path::Path, run: RunId) -> Result<usize, String> {
    produce_failed_run_after(path, run, 1)
}

/// Fails every try the plan allows, each the way a host reports it.
fn produce_failed_run_after(
    path: &std::path::Path,
    run: RunId,
    tries: u16,
) -> Result<usize, String> {
    let journal = Arc::new(FjallJournal::open(path, None).map_err(|e| e.to_string())?);
    let workflow = action_workflow(tries)?;
    let contracts = Box::from([action_contract()?]);
    vb_storage::submit_artifact_with_contracts(
        &journal,
        &workflow,
        RuntimePolicy::Strict,
        &contracts,
    )
    .map_err(|e| format!("artifact submit failed: {e}"))?;

    let shared = StorageRuntimeJournal::shared_journaled(journal.clone());
    let mut runtime = Runtime::new(shard_count()?, ShardConfig::default(), shared)
        .map_err(|e| format!("runtime init failed: {e}"))?;
    runtime
        .submit_direct_with_inputs_grants_and_contracts(
            run,
            workflow.clone(),
            Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
            CapabilitySet::empty(),
            contracts,
        )
        .map_err(|e| format!("submit failed: {e}"))?;
    runtime
        .tick_all()
        .map_err(|e| format!("tick failed: {e}"))?;
    for _ in 0..tries {
        fail_pending_action(&mut runtime, run, tries)?;
    }

    let events = journal.events_for_run(run).map_err(|e| e.to_string())?;
    check_condition!(
        events
            .iter()
            .any(|e| matches!(e, JournalEvent::RetryCheckpoint { .. })),
        "failure boundary must persist a durable retry checkpoint"
    );
    Ok(events.len())
}

fn fail_pending_action(runtime: &mut Runtime, run: RunId, tries: u16) -> Result<(), String> {
    let failure = if tries > 1 {
        ActionFailureCode::Timeout.into()
    } else {
        non_retryable_failure()
    };
    runtime
        .fail_action(pending_ticket(runtime, run)?, failure)
        .map_err(|e| format!("fail_action failed: {e}"))?;
    runtime
        .tick_all()
        .map(|_| ())
        .map_err(|e| format!("tick failed: {e}"))
}

fn produce_completed_run(path: &std::path::Path, run: RunId) -> Result<usize, String> {
    let journal = Arc::new(FjallJournal::open(path, None).map_err(|e| e.to_string())?);
    let workflow = completed_workflow()?;
    vb_storage::submit_artifact_with_contracts(&journal, &workflow, RuntimePolicy::Strict, &[])
        .map_err(|e| format!("artifact submit failed: {e}"))?;

    let shared = StorageRuntimeJournal::shared_journaled(journal.clone());
    let mut runtime = Runtime::new(shard_count()?, ShardConfig::default(), shared)
        .map_err(|e| format!("runtime init failed: {e}"))?;
    runtime
        .submit_direct(run, workflow.clone())
        .map_err(|e| format!("submit failed: {e}"))?;
    runtime
        .tick_all()
        .map_err(|e| format!("tick failed: {e}"))?;

    let events = journal.events_for_run(run).map_err(|e| e.to_string())?;
    check_assert_eq!(runtime.counters_snapshot().runs_completed, 1);
    Ok(events.len())
}

fn run_cli(args: &[&std::ffi::OsStr]) -> Result<Output, String> {
    let _guard = journal_guard::acquire().map_err(|error| error.to_string())?;
    std::process::Command::new(env!("CARGO_BIN_EXE_velvet-ballistics"))
        .args(args)
        .output()
        .map_err(|e| format!("failed to spawn CLI binary: {e}"))
}

fn events_count(path: &std::path::Path, run: RunId) -> Result<usize, String> {
    let journal = FjallJournal::open(path, None).map_err(|e| e.to_string())?;
    journal
        .events_for_run(run)
        .map(|e| e.len())
        .map_err(|e| e.to_string())
}

#[test]
fn cli_retry_reexecutes_the_failed_step() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let path = dir.path().to_path_buf();
    let run = RunId::new(91_001);
    let before = produce_failed_run(&path, run)?;

    let run_id = run.get().to_string();
    let output = run_cli(&[
        std::ffi::OsStr::new("retry"),
        std::ffi::OsStr::new(&run_id),
        std::ffi::OsStr::new("--step"),
        std::ffi::OsStr::new("0"),
        std::ffi::OsStr::new("--db"),
        path.as_os_str(),
    ])?;
    check_condition!(
        output.status.success(),
        "retry must succeed; stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );

    let journal = FjallJournal::open(&path, None).map_err(|e| e.to_string())?;
    let events = journal.events_for_run(run).map_err(|e| e.to_string())?;
    let appended = events.get(before..).unwrap_or_default();
    check_condition!(
        matches!(
            appended,
            [
                JournalEvent::StepStarted {
                    step: StepIdx::ZERO,
                    attempt: 2,
                    ..
                },
                JournalEvent::ActionScheduledTicket { ticket, .. },
            ] if ticket.step == StepIdx::ZERO && ticket.run_attempt == 2 && ticket.attempt == 1
        ),
        "retry must start step 0 in run attempt 2 with action attempt 1 and dispatch its action: {appended:?}"
    );
    Ok(())
}

#[test]
fn cli_retry_rejects_wrong_step_without_mutation() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let path = dir.path().to_path_buf();
    let run = RunId::new(91_002);
    let before = produce_failed_run(&path, run)?;

    let run_id = run.get().to_string();
    let output = run_cli(&[
        std::ffi::OsStr::new("retry"),
        std::ffi::OsStr::new(&run_id),
        std::ffi::OsStr::new("--step"),
        std::ffi::OsStr::new("7"),
        std::ffi::OsStr::new("--db"),
        path.as_os_str(),
    ])?;
    check_condition!(
        !output.status.success(),
        "retry with a stale step must fail"
    );

    let after = events_count(&path, run)?;
    check_assert_eq!(before, after, "rejection must not mutate the journal");
    Ok(())
}

#[test]
fn cli_retry_rejects_non_failed_run_without_mutation() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let path = dir.path().to_path_buf();
    let run = RunId::new(91_003);
    let before = produce_completed_run(&path, run)?;

    let run_id = run.get().to_string();
    let output = run_cli(&[
        std::ffi::OsStr::new("retry"),
        std::ffi::OsStr::new(&run_id),
        std::ffi::OsStr::new("--step"),
        std::ffi::OsStr::new("0"),
        std::ffi::OsStr::new("--db"),
        path.as_os_str(),
    ])?;
    check_condition!(
        !output.status.success(),
        "retry on a completed run must fail"
    );

    let after = events_count(&path, run)?;
    check_assert_eq!(before, after, "rejection must not mutate the journal");
    Ok(())
}

fn retry_first_step(path: &std::path::Path, run: RunId) -> Result<(), String> {
    let output = run_cli(&[
        std::ffi::OsStr::new("retry"),
        std::ffi::OsStr::new(&run.get().to_string()),
        std::ffi::OsStr::new("--step"),
        std::ffi::OsStr::new("0"),
        std::ffi::OsStr::new("--db"),
        path.as_os_str(),
    ])?;
    check_condition!(
        output.status.success(),
        "retry must succeed; stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}

/// Opens the run the way a server does and settles nothing.
fn resume(path: &std::path::Path, run: RunId) -> Result<Runtime, String> {
    let journal = Arc::new(FjallJournal::open(path, None).map_err(|e| e.to_string())?);
    let shared = StorageRuntimeJournal::shared_journaled(journal);
    let mut runtime = Runtime::new(shard_count()?, ShardConfig::default(), shared)
        .map_err(|e| format!("runtime init failed: {e}"))?;
    runtime
        .recover_and_resume(run)
        .map_err(|e| format!("resume failed: {e}"))?;
    runtime
        .tick_all()
        .map_err(|e| format!("tick failed: {e}"))?;
    Ok(runtime)
}

/// `retry` returns while the action is pending. Another process has to be able
/// to go on from there, and the operator to retry again if that fails too.
fn retried_run_survives_the_command(run: RunId, tries: u16) -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let path = dir.path();
    produce_failed_run_after(path, run, tries)?;
    for attempt in 2..=3 {
        retry_first_step(path, run)?;
        let mut runtime = resume(path, run)?;
        let ticket = pending_ticket(&runtime, run)?;
        check_assert_eq!((ticket.run_attempt, ticket.attempt), (attempt, 1));
        for next in 2..=tries {
            fail_pending_action(&mut runtime, run, tries)?;
            check_assert_eq!(runtime.counters_snapshot().runs_failed, 0);
            let ticket = pending_ticket(&runtime, run)?;
            check_assert_eq!((ticket.run_attempt, ticket.attempt), (attempt, next));
        }
        fail_pending_action(&mut runtime, run, tries)?;
        check_assert_eq!(runtime.counters_snapshot().runs_failed, 1);
    }
    Ok(())
}

#[test]
fn cli_retry_accepts_a_run_whose_action_used_all_its_tries() -> Result<(), String> {
    retried_run_survives_the_command(RunId::new(91_004), 2)
}

#[test]
fn cli_retry_leaves_a_run_that_another_process_resumes() -> Result<(), String> {
    retried_run_survives_the_command(RunId::new(91_005), 1)
}

#[test]
fn completed_retry_explains_start_over() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let run = RunId::new(91099);
    let before = produce_completed_run(dir.path(), run)?;
    let output = run_cli(&[
        "retry".as_ref(),
        "91099".as_ref(),
        "--step".as_ref(),
        "0".as_ref(),
        "--db".as_ref(),
        dir.path().as_os_str(),
    ])?;
    let reason = String::from_utf8_lossy(&output.stderr);
    check_condition!(
        !output.status.success() && reason.contains("completed") && reason.contains("--from-start"),
        "unexpected refusal: {reason}"
    );
    check_assert_eq!(events_count(dir.path(), run)?, before);
    Ok(())
}

#[test]
fn journaled_start_over_requires_fresh_host_secret() -> Result<(), Box<dyn std::error::Error>> {
    const KEY: &str = "VB_START_OVER_TEST_TOKEN";
    let _guard = journal_guard::acquire()?;
    for defaults in [
        "",
        "inputs:\n  config: {is: object, default: {}, fields: {count: {is: number, default: 3}}}\n",
    ] {
        let dir = tempfile::tempdir()?;
        let db = dir.path().join("journal");
        let yaml = dir.path().join("workflow.yaml");
        let input = dir.path().join("empty.bin");
        std::fs::write(
            &yaml,
            format!(
                "version: velvet-ballistics/v1\nname: start_over\nwhen: {{manual: {{}}}}\nsecrets: {{token: {KEY}}}\n{defaults}steps:\n  - id: done\n    finish: {{result: '$secrets.token'}}\n"
            ),
        )?;
        std::fs::write(&input, b"")?;
        let command = || std::process::Command::new(env!("CARGO_BIN_EXE_velvet-ballistics"));
        let receipt = |output: Output| -> Result<RunId, Box<dyn std::error::Error>> {
            check_condition!(output.status.success(), "{output:?}");
            let value: serde_json::Value =
                serde_saphyr::from_str(std::str::from_utf8(&output.stdout)?)?;
            Ok(RunId::new(
                value
                    .get("run_id")
                    .and_then(serde_json::Value::as_u64)
                    .ok_or("missing run")?,
            ))
        };
        let old = receipt(
            command()
                .arg("submit")
                .arg(&yaml)
                .arg("--input-bin")
                .arg(&input)
                .arg("--db")
                .arg(&db)
                .args(["--durability", "journaled", "--emit", "yaml"])
                .env(KEY, "original-token")
                .output()?,
        )?;
        let before = FjallJournal::open(&db, None)?.events_for_run_full(old)?;
        let mut retry = command();
        retry
            .args(["retry", &old.get().to_string(), "--from-start", "--db"])
            .arg(&db)
            .args(["--emit", "yaml"]);
        let missing = retry.env_remove(KEY).output()?;
        check_condition!(
            !missing.status.success()
                && String::from_utf8_lossy(&missing.stderr).contains("SECRET_UNAVAILABLE"),
            "{missing:?}"
        );
        let new = receipt(retry.env(KEY, "fresh-token").output()?)?;
        check_condition!(old != new);
        let journal = FjallJournal::open(&db, None)?;
        check_assert_eq!(journal.events_for_run_full(old)?, before);
        let rows = journal.events_for_run_full(new)?;
        check_condition!(rows.iter().any(|row| matches!(
            row,
            JournalEvent::RunAdmissionBudget {
                policy: RuntimePolicy::Journaled,
                ..
            }
        )));
        drop(journal);
        let resumed = command()
            .args(["resume", &new.get().to_string(), "--db"])
            .arg(&db)
            .env(KEY, "fresh-token")
            .output()?;
        check_condition!(
            resumed.status.success()
                && String::from_utf8_lossy(&resumed.stdout).contains("run result: restricted"),
            "{resumed:?}"
        );
    }
    Ok(())
}

#[path = "durable_retry_cli/restarts.rs"]
mod restarts;
