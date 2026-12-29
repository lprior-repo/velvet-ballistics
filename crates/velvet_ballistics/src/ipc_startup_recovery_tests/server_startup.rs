//! Replays specs/tla/ServerStartup.tla through both halves of the real start. A crash
//! drops the engine after some runs were settled and keeps only the store.
use super::*;
use std::collections::BTreeMap;
use vb_storage::{EventSeq, JournalEvent};

/// The rows of a sound seeded run with its header, and the rows that make it too long.
const ROW_LIMIT: usize = 16;

fn run(id: u64) -> TestResult<RunId> {
    Ok(RunId::new(
        id.checked_add(600).ok_or("startup run id overflow")?,
    ))
}

fn store_run(service: &IpcJournalService, id: u64, kind: char) -> TestResult {
    let run = run(id)?;
    match kind {
        'L' => drop(seed_startup_run(service, run, true)?),
        'O' => drop(seed_startup_run(service, run, false)?),
        'E' => seed_expired_pending_run(service, run)?,
        'B' | 'D' => {
            seed_startup_run(service, run, true)?;
            let held = service.journal.events_for_run_full(run)?.len();
            let first = u64::try_from(held)?;
            if kind == 'D' {
                let kind = vb_storage::RecordKind::RunAdmission;
                service
                    .journal
                    .inject_raw_event(run, EventSeq::new(1), kind, &[0; 40])?;
            } else {
                let end = first.checked_add(16).ok_or("step sequence overflow")?;
                let rows: Vec<_> = (first..end).map(|seq| step(run, seq)).collect();
                service.journal.append_strict_batch(&rows)?;
            }
        }
        other => return Err(format!("unknown kind {other}").into()),
    }
    Ok(())
}

fn step(run: RunId, seq: u64) -> JournalEvent {
    JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(seq),
        step: StepIdx::ZERO,
        attempt: 1,
    }
}

/// One start on what the store holds. `settled` ends it after that many runs.
fn start_until(service: &IpcJournalService, settled: Option<u64>) -> TestResult<String> {
    let mut stored = startup::find_stored_runs(&service.journal, ROW_LIMIT)?;
    if let Some(settled) = settled {
        stored.keep_until(run(settled)?);
    }
    let mut runtime = one_place(service, stored.policy)?;
    let report = startup::recover_stored_runs(service, &mut runtime, stored)?;
    let mut held = String::new();
    for id in 1..=2 {
        let target = run(id)?;
        let active = runtime.lookup_pending_action_ticket(target, 0).is_some();
        let waits = report.waiting.first() == Some(target);
        let aside = report.set_aside.iter().any(|left| left.run == target);
        held.push(match (active, waits, aside) {
            (true, false, false) => 'a',
            (false, true, false) => 'w',
            (false, false, true) => 's',
            (false, false, false) => '-',
            other => return Err(format!("run {id} is {other:?}").into()),
        });
    }
    Ok(held)
}

fn one_place(
    service: &IpcJournalService,
    policy: RuntimePolicy,
) -> TestResult<vb_runtime::runtime::Runtime> {
    let journal =
        vb_runtime::journal::RuntimeJournalConfig::new(vb_storage::DurabilityProfile::Journaled)
            .shared_journal(Arc::clone(&service.journal), Arc::clone(&service.queue))?;
    let config = vb_runtime::shard::ShardConfig {
        policy,
        max_active_runs: 1,
        ..vb_runtime::shard::ShardConfig::default()
    };
    Ok(
        vb_runtime::runtime::Runtime::new(NonZeroUsize::MIN, config, journal)
            .map_err(|error| format!("valid test configuration: {error:?}"))?,
    )
}

/// How many of the two runs the store holds as over.
fn over(service: &IpcJournalService) -> TestResult<Vec<bool>> {
    let mut over = Vec::new();
    let rows = NonZeroUsize::new(ROW_LIMIT).ok_or("limit")?;
    service
        .journal
        .try_for_each_startup_run_bounded(rows, NonZeroUsize::MAX, |found| {
            over.push(matches!(found.state, StartupRunState::Over));
            Ok::<(), vb_storage::JournalError>(())
        })?;
    Ok(over)
}

fn is_over(kinds: &str) -> Vec<bool> {
    kinds.chars().map(|kind| kind == 'O').collect()
}

#[test]
fn a_start_leaves_what_the_model_says_wherever_it_is_cut_off() -> TestResult {
    let mut whole = BTreeMap::new();
    let mut rows = Vec::new();
    for line in include_str!("../../tests/fixtures/server_startup.txt").lines() {
        let fields: Vec<&str> = line.split('|').collect();
        let [before, settled, after, held] = fields.as_slice() else {
            return Err(line.into());
        };
        if *settled == "-" {
            whole.insert(*before, (*after, *held));
        }
        rows.push((line, *before, *settled, *after, *held));
    }
    check_assert_eq!(rows.len(), 100);
    for (line, before, settled, after, held) in rows {
        let dir = tempfile::tempdir()?;
        let service = startup_service(dir.path())?;
        accept_pending_workflow(&service)?;
        for (id, kind) in (1..).zip(before.chars()) {
            store_run(&service, id, kind)?;
        }
        let cut = settled.parse::<u64>().ok();
        let seen = start_until(&service, cut).map_err(|error| format!("{line}: {error}"))?;
        // The engine of a server that died holds nothing.
        if cut.is_none() && seen != held {
            return Err(format!("{line}: the server holds {seen}").into());
        }
        if over(&service)? != is_over(after) {
            return Err(format!("{line}: the store holds other endings").into());
        }
        // The next start finds what this one left behind.
        let (last, held) = whole.get(after).ok_or("no row for the next start")?;
        let seen = start_until(&service, None).map_err(|error| format!("{line}: {error}"))?;
        if seen != *held || over(&service)? != is_over(last) {
            return Err(format!("{line}: the next start holds {seen}").into());
        }
    }
    Ok(())
}
