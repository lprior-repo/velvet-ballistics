use super::*;
use std::path::Path;
use vb_core::action::ActionOutputReady;

type ResultOf<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn open(path: &Path) -> ResultOf<Runtime> {
    let journal = Arc::new(FjallJournal::open(path, None)?);
    let shared = StorageRuntimeJournal::shared_journaled(journal);
    let config = ShardConfig {
        policy: RuntimePolicy::Journaled,
        ..ShardConfig::default()
    };
    Ok(Runtime::new(shard_count()?, config, shared)?)
}

fn seed(path: &Path, run: RunId, tries: u16) -> ResultOf<Runtime> {
    let workflow = action_workflow(tries)?;
    let contracts = Box::from([action_contract()?]);
    let journal = FjallJournal::open(path, None)?;
    vb_storage::submit_artifact_with_contracts(
        &journal,
        &workflow,
        RuntimePolicy::Journaled,
        &contracts,
    )?;
    drop(journal);
    let mut runtime = open(path)?;
    runtime.submit_direct_with_inputs_grants_and_contracts(
        run,
        workflow,
        Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
        CapabilitySet::empty(),
        contracts,
    )?;
    runtime.tick_all()?;
    Ok(runtime)
}

fn retry(path: &Path, run: RunId) -> ResultOf<Output> {
    Ok(run_cli(&[
        "retry".as_ref(),
        run.get().to_string().as_ref(),
        "--db".as_ref(),
        path.as_os_str(),
    ])?)
}

fn refuse(path: &Path, run: RunId, state: &str) -> ResultOf {
    let before = FjallJournal::open(path, None)?.events_for_run_full(run)?;
    let output = retry(path, run)?;
    let reason = String::from_utf8(output.stderr)?;
    check_condition!(
        !output.status.success() && reason.contains(state) && reason.contains("--from-start"),
        "{reason}"
    );
    check_assert_eq!(
        FjallJournal::open(path, None)?.events_for_run_full(run)?,
        before
    );
    Ok(())
}

#[test]
fn journaled_live_and_cancelled_are_not_redriven() -> ResultOf {
    let dir = tempfile::tempdir()?;
    let run = RunId::new(91_201);
    let path = dir.path();
    drop(seed(path, run, 1)?);
    refuse(path, run, "live")?;
    let mut runtime = open(path)?;
    runtime.recover_and_resume(run)?;
    runtime.tick_all()?;
    runtime.cancel_run(run)?;
    runtime.tick_all()?;
    drop(runtime);
    refuse(path, run, "cancelled")
}

fn reject_late_results(
    runtime: &mut Runtime,
    current: ActionTicket,
    old: &[ActionTicket],
) -> ResultOf {
    for &ticket in old {
        // Automatic retries are the same provider call. A redrive is a new call.
        check_assert_eq!(
            ticket.idempotency_key == current.idempotency_key,
            ticket.run_attempt == current.run_attempt,
            "old={ticket:?}, current={current:?}"
        );
        let output = ActionOutputReady {
            output_slot: SlotIdx::new(1),
            value: SlotValue::I64(7),
            taint: vb_core::Taint::Clean,
            encoded_len: 2,
        };
        check_condition!(runtime.complete_action_with_output(ticket, output).is_err());
        check_condition!(
            runtime
                .fail_action(ticket, non_retryable_failure())
                .is_err()
        );
    }
    runtime.tick_all()?;
    check_assert_eq!(pending_ticket(runtime, current.run)?, current);
    Ok(())
}

/// Exhaust every action budget, then drop the runtime on both sides of each CLI redrive.
#[test]
fn journaled_redrive_replenishes_attempts_and_fences_every_old_key() -> ResultOf {
    for tries in 1..=3 {
        let dir = tempfile::tempdir()?;
        let path = dir.path();
        let run = RunId::new(91_202);
        let mut runtime = seed(path, run, tries)?;
        let mut old = Vec::new();
        for generation in 1..=3 {
            if generation > 1 {
                drop(runtime);
                let output = retry(path, run)?;
                check_condition!(output.status.success(), "{output:?}");
                runtime = open(path)?;
                runtime.recover_and_resume(run)?;
                runtime.tick_all()?;
            }
            for attempt in 1..=tries {
                let current = pending_ticket(&runtime, run)?;
                check_assert_eq!(
                    (current.run_attempt, current.attempt),
                    (generation, attempt)
                );
                reject_late_results(&mut runtime, current, &old)?;
                old.push(current);
                fail_pending_action(&mut runtime, run, tries)?;
            }
            check_assert_eq!(runtime.counters_snapshot().runs_failed, 1);
        }
    }
    Ok(())
}

fn admit_action(path: &Path, run: RunId) -> ResultOf<StepIdx> {
    let text = b"version: velvet-ballistics/v1\nname: restart_action\nwhen: {manual: {}}\nsteps:\n  - id: invoke\n    do: {action: '0', with: 7}\n  - id: done\n    finish: {result: '$step.invoke'}\n";
    let workflow = vb_compile::compile_workflow(text)?;
    let step = workflow
        .to_parts()
        .nodes
        .iter()
        .find(|node| matches!(node.kind, CompiledNodeKind::Do { .. }))
        .ok_or("missing action")?
        .id;
    let policy = RuntimePolicy::Journaled;
    // Artifact registries are dense and zero-based, unlike the CLI demo registry.
    let contract = action_contract()?;
    let artifact =
        vb_storage::admission::prepare_compiled_artifact(&workflow, policy, &[contract])?;
    let source = vb_storage::WorkflowSourceRecord {
        digest: WorkflowDigest::from_bytes(*blake3::hash(text).as_bytes()),
        source: text.to_vec(),
    };
    let inputs = vb_storage::RunInputsRecord::new(
        run,
        artifact.digest,
        source.digest,
        &workflow,
        Box::new([]),
    )?;
    let header = vb_storage::RunHeaderRecord {
        run,
        workflow_id: vb_core::WorkflowId::new(0),
        compiled_digest: workflow.digest(),
        status: 0,
        accepted_at_ms: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis()
            .try_into()?,
    };
    let submission = vb_storage::RunSubmission::new(source, artifact, inputs, header)?;
    FjallJournal::open(path, None)?.commit_run_submission(&submission, policy)?;
    Ok(step)
}

fn recover_ticket(path: &Path, run: RunId, step: StepIdx) -> ResultOf<(Runtime, ActionTicket)> {
    let mut runtime = open(path)?;
    runtime.recover_and_resume(run)?;
    runtime.tick_all()?;
    let ticket = runtime
        .lookup_pending_action_ticket(run, u64::from(step.get()))
        .ok_or("missing action ticket")?;
    Ok((runtime, ticket))
}

#[test]
fn journaled_start_over_leaves_failed_run_available_for_redrive() -> ResultOf {
    let dir = tempfile::tempdir()?;
    let path = dir.path();
    let run = RunId::new(91_203);
    let step = admit_action(path, run)?;
    let (mut runtime, original) = recover_ticket(path, run, step)?;
    runtime.fail_action(original, non_retryable_failure())?;
    runtime.tick_all()?;
    check_assert_eq!(runtime.counters_snapshot().runs_failed, 1);
    drop(runtime);
    let before = FjallJournal::open(path, None)?.events_for_run_full(run)?;
    let output = run_cli(&[
        "retry".as_ref(),
        run.get().to_string().as_ref(),
        "--from-start".as_ref(),
        "--db".as_ref(),
        path.as_os_str(),
        "--emit".as_ref(),
        "yaml".as_ref(),
    ])?;
    check_condition!(output.status.success(), "{output:?}");
    let receipt: serde_json::Value = serde_saphyr::from_str(std::str::from_utf8(&output.stdout)?)?;
    let fresh = RunId::new(
        receipt
            .get("run_id")
            .and_then(serde_json::Value::as_u64)
            .ok_or("new run id")?,
    );
    check_assert_ne!(fresh, run);
    let (runtime, new) = recover_ticket(path, fresh, step)?;
    check_assert_eq!((new.run, new.run_attempt, new.attempt), (fresh, 1, 1));
    check_assert_ne!(new.idempotency_key, original.idempotency_key);
    drop(runtime);
    check_assert_eq!(
        FjallJournal::open(path, None)?.events_for_run_full(run)?,
        before
    );
    let output = retry(path, run)?;
    check_condition!(output.status.success(), "{output:?}");
    let after = FjallJournal::open(path, None)?.events_for_run_full(run)?;
    check_assert_eq!(after.get(..before.len()), Some(before.as_slice()));
    check_condition!(
        matches!(after.get(before.len()..), Some([JournalEvent::StepStarted { step: restarted, .. }, JournalEvent::ActionScheduledTicket {ticket, .. }]) if *restarted == step && ticket.run_attempt == 2 && ticket.attempt == 1)
    );
    Ok(())
}
