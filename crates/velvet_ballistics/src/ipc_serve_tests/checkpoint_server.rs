//! Replay CheckpointServer.tla against startup and the real deferred recovery queue.
use super::{IpcJournalService, TestResult, service, startup};
use crate::checkpoint_config::CheckpointConfig;
use std::num::NonZeroUsize;
use vb_core::{RunId, RuntimePolicy};
use vb_runtime::journal::StorageRuntimeJournal;
use vb_runtime::runtime::Runtime;
use vb_runtime::shard::ShardConfig;
use vb_storage::JournalEvent;

const FIRST: RunId = RunId::new(101);
const SECOND: RunId = RunId::new(102);
const SOURCE: &[u8] = b"version: velvet-ballistics/v1\nname: startup_checkpoint\nwhen: {manual: {}}\nsteps:\n  - id: seed\n    set: {output: saved, value: '42'}\n  - id: advance\n    set: {output: advanced, value: '7'}\n  - id: done\n    finish: {result: '$step.seed'}\n";

type Check<T> = Result<T, Box<dyn std::error::Error>>;

fn engine(service: &IpcJournalService) -> Check<Runtime> {
    let config = ShardConfig {
        step_budget_per_tick: 1,
        max_active_runs: 1,
        policy: RuntimePolicy::Strict,
        ..Default::default()
    };
    let journal = StorageRuntimeJournal::shared_strict(service.journal.clone());
    Ok(Runtime::new(NonZeroUsize::MIN, config, journal)?)
}

fn seed(service: &IpcJournalService, run: RunId, save: bool) -> TestResult {
    let mut runtime = engine(service)?;
    let db = &service.journal;
    let plan = vb_compile::compile_workflow(SOURCE).map_err(|err| format!("{err:?}"))?;
    if run == FIRST {
        vb_storage::submit_artifact_with_contracts(db, &plan, RuntimePolicy::Strict, &[])?;
    }
    runtime.submit_direct(run, plan)?;
    runtime.tick_all()?;
    let rows = db.events_for_run_full(run)?;
    let image = runtime.image_of_rows(run, &rows)?.ok_or("not paused")?;
    if save {
        db.put_checkpoint(run, image.covers().last, &image.store()?)?;
    }
    Ok(())
}

fn policy(name: &str) -> Check<CheckpointConfig> {
    let (rows, bytes, mode) = match name {
        "default" => (None, None, None),
        "zeroOn" => (Some("0"), None, Some("on")),
        "on" => (Some("1"), None, Some("on")),
        "shadow" => (None, None, Some("shadow")),
        "tiny" => (Some("1"), Some("1"), Some("on")),
        _ => return Err(name.to_owned().into()),
    };
    Ok(CheckpointConfig::parse(rows, bytes, mode)?)
}

fn drain(report: &mut startup::StartupReport, outcome: &str) -> TestResult {
    let (selected, matches, rejection) = match outcome {
        "quiet" => return check_quiet(report),
        "refused" => (0, 0, None),
        "selected" => (1, 0, None),
        "match" => (1, 1, None),
        "large" => (0, 0, Some("Image.TooLarge")),
        "missing" => (0, 0, Some("Missing")),
        _ => return Err(outcome.to_owned().into()),
    };
    let mut expected = vec![format!(
        "checkpoint startup: attempts=1 selected={selected} shadow_matches={matches} shadow_mismatches=0"
    )];
    if let Some(reason) = rejection {
        expected.push(format!("checkpoint rejected: reason={reason} count=1"));
    }
    check_assert_eq!(report.checkpoints.take_lines(), expected);
    check_quiet(report)
}

fn check_quiet(report: &mut startup::StartupReport) -> TestResult {
    check_assert_eq!(report.checkpoints.take_lines(), Vec::<String>::new());
    check_condition!(report.set_aside.is_empty());
    check_condition!(report.expired.is_empty());
    Ok(())
}

fn retry(
    service: &IpcJournalService,
    runtime: &mut Runtime,
    report: &mut startup::StartupReport,
) -> TestResult {
    let mut names = std::mem::take(&mut report.available_names);
    startup::Recovery {
        service,
        runtime,
        names: &mut names,
    }
    .recover_waiting(report)?;
    report.available_names = names;
    Ok(())
}

fn release(runtime: &mut Runtime, service: &IpcJournalService) -> TestResult {
    runtime.tick_all()?;
    check_assert_eq!(runtime.occupancy().runs, 0);
    let rows = service.journal.events_for_run_full(FIRST)?;
    check_condition!(matches!(
        rows.last(),
        Some(JournalEvent::RunFinished { .. })
    ));
    Ok(())
}

fn replay(
    config: CheckpointConfig,
    image: bool,
    [first, second, duplicate]: [&str; 3],
) -> TestResult {
    let dir = tempfile::tempdir()?;
    let service = service(&dir)?;
    seed(&service, FIRST, true)?;
    seed(&service, SECOND, image)?;
    let mut runtime = engine(&service)?;
    let stored = startup::find_stored_runs(&service.journal, 100)?;
    let mut report = startup::recover_configured(&service, &mut runtime, stored, config)?;
    check_condition!(report.set_aside.is_empty(), "{:?}", report.set_aside);
    runtime
        .inspect_run_state(FIRST)
        .map_err(|e| format!("first: {e}"))?;
    check_assert_eq!(report.waiting.first(), Some(SECOND));
    drain(&mut report, first)?;
    retry(&service, &mut runtime, &mut report)?;
    check_assert_eq!(report.waiting.first(), Some(SECOND));
    check_quiet(&mut report)?;
    release(&mut runtime, &service)?;
    retry(&service, &mut runtime, &mut report)?;
    check_assert_eq!(report.waiting.len(), 0);
    runtime
        .inspect_run_state(SECOND)
        .map_err(|e| format!("second: {e}"))?;
    drain(&mut report, second)?;
    let result = report.checkpoints.recover(&mut runtime, SECOND);
    check_condition!(matches!(
        result,
        Err(vb_runtime::RuntimeError::RunAlreadyExists)
    ));
    drain(&mut report, duplicate)
}

#[test]
fn checkpoint_server_replays_tlc_policy_through_waiting() -> TestResult {
    let mut cases = std::collections::BTreeSet::new();
    for row in include_str!("../../tests/fixtures/checkpoint_server.txt").lines() {
        let fields = row.split('|').collect::<Vec<_>>();
        let [name, saved, first, second, duplicate] = fields[..] else {
            return Err(row.into());
        };
        let image = match saved {
            "TRUE" => true,
            "FALSE" => false,
            _ => return Err(row.into()),
        };
        check_condition!(cases.insert((name, image)));
        replay(policy(name)?, image, [first, second, duplicate])
            .map_err(|error| format!("{row}: {error}"))?;
    }
    check_assert_eq!(cases.len(), 10);
    Ok(())
}
