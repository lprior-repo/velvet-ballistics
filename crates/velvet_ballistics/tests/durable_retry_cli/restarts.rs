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
