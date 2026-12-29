use super::*;
use std::path::Path;
use vb_core::action::ActionOutputReady;
use vb_storage::EventSeq;

type ResultOf<T = ()> = Result<T, Box<dyn std::error::Error>>;
const RUN: RunId = RunId::new(96);
const SOURCE: &str = r#"version: velvet-ballistics/v1
name: operator_repeat
when: {manual: {}}
steps:
  - id: first
    set: {output: seed, value: '1'}
  - id: bounded_repeat
    repeat:
      max_attempts: 2
      steps:
        - id: act
          do: {action: '0', input: '$step.first'}
  - id: done
    finish: {result: seed}
"#;

fn failed_body(path: &Path) -> ResultOf<(StepIdx, SlotIdx)> {
    let journal = Arc::new(FjallJournal::open(path, None)?);
    let plan = vb_compile::compile_workflow(SOURCE.as_bytes())?;
    let action = (0..plan.node_count())
        .filter_map(|i| plan.node(StepIdx::new(i)))
        .find(|n| matches!(n.kind, CompiledNodeKind::Do { .. }))
        .ok_or("missing action")?;
    let step = action.id;
    let slot = action.output.slot().ok_or("missing output")?;
    check_assert_ne!(step, plan.entry());
    let contracts = Box::from([action_contract()?]);
    vb_storage::submit_artifact_with_contracts(&journal, &plan, RuntimePolicy::Strict, &contracts)?;
    let mut runtime = Runtime::new(
        shard_count()?,
        ShardConfig::default(),
        StorageRuntimeJournal::shared_strict(journal),
    )?;
    runtime.submit_direct_with_inputs_grants_and_contracts(
        RUN,
        plan,
        Box::default(),
        CapabilitySet::empty(),
        contracts,
    )?;
    runtime.tick_all()?;
    let ticket = runtime
        .lookup_pending_action_ticket(RUN, u64::from(step.get()))
        .ok_or("first ticket")?;
    runtime.fail_action(ticket, non_retryable_failure())?;
    runtime.tick_all()?;
    check_assert_eq!(runtime.counters_snapshot().runs_failed, 1);
    Ok((step, slot))
}

fn cli(path: &Path, command: &str) -> ResultOf<Output> {
    Ok(run_cli(&[
        command.as_ref(),
        "96".as_ref(),
        "--db".as_ref(),
        path.as_os_str(),
        "--emit".as_ref(),
        "yaml".as_ref(),
    ])?)
}

fn redrive(path: &Path) -> ResultOf<(StepIdx, SlotIdx)> {
    let body = failed_body(path)?;
    let retry = cli(path, "retry")?;
    check_condition!(retry.status.success(), "{retry:?}");
    Ok(body)
}

#[test]
fn vb096_replay_after_operator_retry_in_repeat() -> ResultOf {
    let dir = tempfile::tempdir()?;
    let path = dir.path();
    let (step, output_slot) = redrive(path)?;
    let mut runtime = resume(path, RUN)?;
    for _ in 0..2 {
        let ticket = runtime
            .lookup_pending_action_ticket(RUN, u64::from(step.get()))
            .ok_or("body ticket")?;
        check_assert_eq!((ticket.run_attempt, ticket.attempt), (2, 1));
        runtime.complete_action_from_ipc(
            ticket,
            ActionOutputReady {
                output_slot,
                value: SlotValue::I64(6),
                taint: vb_core::Taint::Clean,
                encoded_len: 2,
            },
        )?;
        runtime.tick_all()?;
    }
    check_assert_eq!(runtime.counters_snapshot().runs_completed, 1);
    drop(runtime);
    let before = FjallJournal::open(path, None)?.events_for_run_full(RUN)?;
    let output = cli(path, "replay")?;
    check_condition!(output.status.success(), "{output:?}");
    let report: serde_json::Value = serde_saphyr::from_str(std::str::from_utf8(&output.stdout)?)?;
    check_assert_eq!(
        report.get("terminal").and_then(|v| v.as_str()),
        Some("RunFinished")
    );
    let events = report
        .get("events")
        .and_then(|v| v.as_array())
        .ok_or("events")?;
    let steps: Vec<_> = events
        .iter()
        .filter(|e| e.get("type").and_then(|v| v.as_str()) == Some("StepStarted"))
        .map(|e| e.get("step").and_then(|v| v.as_u64()).ok_or("step"))
        .collect::<Result<_, _>>()?;
    check_assert_eq!(steps, vec![2, 3, 4, 2, 3, 4, 5, 6]);
    check_assert_eq!(
        FjallJournal::open(path, None)?.events_for_run_full(RUN)?,
        before
    );
    Ok(())
}

#[test]
fn vb096_replay_checks_later_steps_after_operator_retry() -> ResultOf {
    let dir = tempfile::tempdir()?;
    let path = dir.path();
    redrive(path)?;
    let journal = FjallJournal::open(path, None)?;
    let seq = EventSeq::new(journal.events_for_run_full(RUN)?.len().try_into()?);
    journal.append_strict(&JournalEvent::StepStarted {
        run: RUN,
        seq,
        step: StepIdx::new(6),
        attempt: 2,
    })?;
    drop(journal);
    let output = cli(path, "replay")?;
    check_condition!(
        !output.status.success()
            && String::from_utf8_lossy(&output.stderr)
                .contains("step 6 is not a control successor of step 2"),
        "{output:?}"
    );
    Ok(())
}

#[test]
fn vb096_operator_retry_cannot_restart_at_entry() -> ResultOf {
    let dir = tempfile::tempdir()?;
    let path = dir.path();
    failed_body(path)?;
    let journal = FjallJournal::open(path, None)?;
    let seq = EventSeq::new(journal.events_for_run_full(RUN)?.len().try_into()?);
    journal.append_strict(&JournalEvent::StepStarted {
        run: RUN,
        seq,
        step: vb_compile::compile_workflow(SOURCE.as_bytes())?.entry(),
        attempt: 2,
    })?;
    drop(journal);
    let output = cli(path, "replay")?;
    check_condition!(
        !output.status.success()
            && String::from_utf8_lossy(&output.stderr)
                .contains("retry start does not match the failed step and checkpoint"),
        "{output:?}"
    );
    Ok(())
}
