//! Binds specs/tla/StartupIsolation.tla to what startup does with a run, not only to what
//! it decides: each row is one real stored run that goes through `recover_one`.
use super::*;
use startup::{Recovery, StartupReport, StoredRun, WAITING_RUN_LIMIT};
use vb_storage::{EventSeq, JournalEvent};

const RUN: RunId = RunId::new(540);
const OTHER: RunId = RunId::new(541);

/// Stores the run that comes to `outcome`, and returns the runtime that meets it.
fn meet(service: &IpcJournalService, outcome: &str) -> TestResult<vb_runtime::runtime::Runtime> {
    if outcome == "Expired" {
        accept_pending_workflow(service)?;
        seed_expired_pending_run(service, RUN)?;
    } else {
        seed_startup_run(service, RUN, outcome != "AlreadyTerminal")?;
    }
    let mut runtime = startup_runtime(service)?;
    match outcome {
        "Refused" => {
            let rows = service.journal.events_for_run_full(RUN)?.len();
            service
                .journal
                .insert_event_unchecked(&JournalEvent::StepStarted {
                    run: RUN,
                    seq: EventSeq::new(
                        u64::try_from(rows)?
                            .checked_add(3)
                            .ok_or("refused sequence overflow")?,
                    ),
                    step: StepIdx::ZERO,
                    attempt: 1,
                })?;
        }
        "NoPlace" => {
            seed_startup_run(service, OTHER, true)?;
            runtime = small_runtime(service)?;
            runtime.recover_stored_run(OTHER)?;
            service.flush_startup_journal()?;
        }
        "Broken" => {
            // The store refuses what waits in the queue, whichever run is asked for.
            service.queue.enqueue_journaled(JournalEvent::StepStarted {
                run: RUN,
                seq: EventSeq::ZERO,
                step: StepIdx::ZERO,
                attempt: 1,
            })?;
        }
        _ => {}
    }
    Ok(runtime)
}

fn small_runtime(service: &IpcJournalService) -> TestResult<vb_runtime::runtime::Runtime> {
    let journal =
        vb_runtime::journal::RuntimeJournalConfig::new(vb_storage::DurabilityProfile::Journaled)
            .shared_journal(Arc::clone(&service.journal), Arc::clone(&service.queue))?;
    let config = vb_runtime::shard::ShardConfig {
        max_active_runs: 1,
        ..vb_runtime::shard::ShardConfig::default()
    };
    Ok(
        vb_runtime::runtime::Runtime::new(NonZeroUsize::MIN, config, journal)
            .map_err(|error| format!("valid test configuration: {error:?}"))?,
    )
}

fn report_with(room: &str) -> TestResult<StartupReport> {
    let mut report = StartupReport::default();
    let waiting = match room {
        "Room" => WAITING_RUN_LIMIT - 1,
        "Full" => WAITING_RUN_LIMIT,
        other => return Err(other.into()),
    };
    for id in 0..waiting {
        report.waiting.push(StoredRun {
            run: RunId::new(
                u64::try_from(id)?
                    .checked_add(1_000_000)
                    .ok_or("waiting run id overflow")?,
            ),
            artifact: None,
        });
    }
    Ok(report)
}

/// The step of the model, read from what is left behind and never from the decision.
fn seen_step(
    stopped: bool,
    waited: bool,
    report: &StartupReport,
    rows_added: &[JournalEvent],
) -> TestResult<&'static str> {
    let aside: Vec<_> = report.set_aside.iter().map(|left| left.run).collect();
    let failed = matches!(rows_added, [JournalEvent::RunFailedEvent { run, .. }] if *run == RUN);
    Ok(
        match (stopped, waited, aside.as_slice(), report.expired.as_slice()) {
            (true, false, [], []) if rows_added.is_empty() => "Stop",
            (false, true, [], []) if rows_added.is_empty() => "Wait",
            (false, false, [RUN], []) if rows_added.is_empty() => "SetAside",
            (false, false, [], [RUN]) if failed => "FailRun",
            (false, false, [], []) if rows_added.is_empty() => "Next",
            other => return Err(format!("no single step: {other:?} {rows_added:?}").into()),
        },
    )
}

fn stored_rows(service: &IpcJournalService) -> TestResult<Vec<JournalEvent>> {
    let mut rows = Vec::new();
    for seq in 0..64 {
        let Some(bytes) = service.journal.get_event_bytes(RUN, EventSeq::new(seq))? else {
            continue;
        };
        let (_, event) = vb_storage::codec::decode_journal_event(
            &bytes,
            vb_storage::MAGIC_JOURNAL_EVENT,
            vb_storage::MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;
        rows.push(event);
    }
    Ok(rows)
}

#[test]
fn every_tlc_step_is_what_startup_does_with_a_stored_run() -> TestResult {
    let fixture = include_str!("../../tests/fixtures/startup_isolation.txt");
    let mut rows = 0;
    for line in fixture.lines() {
        let fields: Vec<&str> = line.split('|').collect();
        let [outcome, room, step] = fields.as_slice() else {
            return Err(line.into());
        };
        let dir = tempfile::tempdir()?;
        let service = startup_service(dir.path())?;
        let mut runtime = meet(&service, outcome)?;
        let mut report = report_with(room)?;
        let waiting = report.waiting.len();
        let before = stored_rows(&service)?;
        let result = Recovery {
            service: &service,
            runtime: &mut runtime,
            names: &mut Default::default(),
        }
        .recover_one(
            StoredRun {
                run: RUN,
                artifact: None,
            },
            &mut report,
        );
        let after = stored_rows(&service)?;
        let added = after
            .strip_prefix(before.as_slice())
            .ok_or_else(|| format!("{line}: rows changed"))?;
        let waited = report.waiting.len() == waiting + 1;
        let seen = seen_step(result.is_err(), waited, &report, added)
            .map_err(|error| format!("{line}: {error}; {result:?}"))?;
        if seen != *step {
            return Err(format!("{line}: startup did {seen}; {result:?}").into());
        }
        if *step != "Stop" {
            let served = runtime.lookup_pending_action_ticket(RUN, 0).is_some();
            check_assert_eq!(served, *outcome == "Resumed");
        }
        rows += 1;
    }
    check_assert_eq!(rows, 12);
    Ok(())
}

#[test]
fn waiting_reasons_survive_more_than_the_refusal_cache() -> TestResult {
    let dir = tempfile::tempdir()?;
    let service = startup_service(dir.path())?;
    let mut runtime = meet(&service, "NoPlace")?;
    let mut report = StartupReport::default();
    let count = u64::try_from(vb_runtime::queries::SET_ASIDE_LIMIT)?
        .checked_add(1)
        .ok_or("count")?;
    for id in 0..count {
        let run = RunId::new(1_000_000_u64.checked_add(id).ok_or("id")?);
        Recovery {
            service: &service,
            runtime: &mut runtime,
            names: &mut Default::default(),
        }
        .recover_one(
            StoredRun {
                run,
                artifact: None,
            },
            &mut report,
        )?;
    }
    check_assert_eq!(u64::try_from(report.waiting.len())?, count);
    check_assert_eq!(runtime.waiting_count(), count);
    let (entries, more, total) = runtime.list_set_aside(RunId::new(0), 1);
    check_assert_eq!(total, count);
    check_assert_eq!(more, true);
    let first = entries.first().ok_or("missing waiting run")?;
    check_assert_eq!(first.run, RunId::new(1_000_000));
    let reason = vb_runtime::RuntimeError::ActiveRunCapacityExceeded {
        capacity: runtime.occupancy().runs,
    };
    check_assert_eq!(first.reason.as_str(), reason.to_string().as_str());
    Ok(())
}

#[test]
fn enabled_startup_counts_missing_image_and_still_installs_full_replay() -> TestResult {
    let dir = tempfile::tempdir()?;
    let service = startup_service(dir.path())?;
    seed_startup_run(&service, RUN, true)?;
    let mut runtime = startup_runtime(&service)?;
    let stored = startup::find_stored_runs(&service.journal, STARTUP_HEADER_SCAN_LIMIT)?;
    let config = crate::checkpoint_config::CheckpointConfig::parse(None, None, Some("shadow"))?;
    let mut report = startup::recover_configured(&service, &mut runtime, stored, config)?;
    check_assert_eq!(runtime.lookup_pending_action_ticket(RUN, 0).is_some(), true);
    let lines = report.checkpoints.take_lines();
    check_assert_eq!(
        lines.last().map(String::as_str),
        Some("checkpoint rejected: reason=Missing count=1")
    );
    check_assert_eq!(report.checkpoints.take_lines().is_empty(), true);
    Ok(())
}
