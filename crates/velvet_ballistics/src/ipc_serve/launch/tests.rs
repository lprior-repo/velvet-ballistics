use super::super::startup_recovery_tests::seed_startup_run;
use super::*;
use vb_core::RunId;
type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
const FIRST: RunId = RunId::new(71);
const SECOND: RunId = RunId::new(72);

fn duplicate(service: &IpcJournalService) -> TestResult {
    // Byte-identical retries are idempotent. Conflict at the admission sequence.
    service
        .queue
        .enqueue_journaled(vb_storage::JournalEvent::RunAccepted {
            run: FIRST,
            seq: vb_storage::EventSeq::new(0),
            workflow: vb_core::WorkflowDigest::from_bytes([55; 32]),
        })?;
    Ok(())
}

fn start(
    dir: &Path,
    reporter: &IpcReporter,
    fault: usize,
) -> TestResult<Result<Session, CliExitCode>> {
    let service = open_service(&dir.join("db"), reporter).map_err(|_| "open")?;
    for id in [FIRST, SECOND] {
        seed_startup_run(&service, id, true)?;
    }
    let config = vb_runtime::shard::ShardConfig {
        policy: RuntimePolicy::Strict,
        max_active_runs: 1,
        ..Default::default()
    };
    let journal = shared_journal(&service, reporter).map_err(|_| "journal")?;
    let mut runtime = Runtime::new(NonZeroUsize::MIN, config, journal)?;
    let stored = startup::find_stored_runs(&service.journal, STARTUP_HEADER_SCAN_LIMIT)?;
    let config = CheckpointConfig::parse(None, None, None)?;
    if fault == 1 {
        duplicate(&service)?;
    }
    Ok(
        recover(&service, &mut runtime, stored, config, reporter).map(|(recovered, resolver)| {
            Session {
                service,
                runtime,
                recovered,
                resolver,
            }
        }),
    )
}

fn replay(fault: usize, rows: &[[usize; 8]]) -> TestResult {
    let dir = tempfile::tempdir()?;
    let mut reporter = IpcReporter::new()?;
    let mut worker = (fault != 3).then(|| CheckpointWorker::new(1, 1));
    DRAIN_OBSERVATIONS.with_borrow_mut(Vec::clear);
    let mut session = start(dir.path(), &reporter, fault)?;
    let mut server = session
        .is_ok()
        .then(|| IpcServer::bind(&dir.path().join("s")))
        .transpose()?;
    // Refusal is terminal. The model retains the last successful observation,
    // not an assertion that draining rolled the runtime back.
    let mut last = (0, 0, 0);
    for (index, row) in rows.iter().enumerate() {
        let [case, step, exit, drains, first, second, waiting, oversized] = *row;
        check_assert_eq!(
            (case, step),
            (fault, index.checked_add(1).ok_or("step overflow")?)
        );
        let outcome = if step == 1 {
            session.as_ref().map(|_| ()).map_err(|e| *e)
        } else {
            let s = session.as_mut().map_err(|_| "continued after refusal")?;
            match step {
                2 | 5 => {
                    if step == 5 {
                        s.runtime.cancel_run(FIRST)?;
                    }
                    if fault == 2 {
                        duplicate(&s.service)?;
                    }
                    match s.poll(server.as_mut().ok_or("missing server")?, &mut reporter) {
                        Ok(alive) => {
                            check_condition!(alive);
                            Ok(())
                        }
                        Err(e) => Err(e),
                    }
                }
                3 => {
                    for _ in 0..8 {
                        maintain(&mut worker, &s.runtime, &reporter);
                    }
                    Ok(())
                }
                4 | 6 | 7 => {
                    if fault == 3 && step == 6 {
                        duplicate(&s.service)?;
                    }
                    s.resume_waiting(&reporter)
                }
                _ => return Err("unexpected action".into()),
            }
        };
        check_assert_eq!(outcome.err().map_or(0, |e| usize::from(u8::from(e))), exit);
        check_assert_eq!(DRAIN_OBSERVATIONS.with_borrow(Vec::len), drains);
        check_assert_eq!(
            worker.as_ref().map_or(0, CheckpointWorker::oversized),
            u64::try_from(oversized)?
        );
        check_assert_eq!(worker.as_ref().map_or(0, CheckpointWorker::failures), 0);
        if exit != 0 {
            check_assert_eq!(step, rows.len());
            check_assert_eq!(last, (first, second, waiting));
            check_condition!(DRAIN_OBSERVATIONS.with_borrow(|calls| calls.iter().all(
                |call| matches!(
                    call,
                    Err(vb_runtime::RuntimeError::StorageJournalAppend { .. })
                )
            )));
            break;
        }
        let s = session.as_ref().map_err(|_| "failed startup")?;
        let pending = |run| usize::from(s.runtime.lookup_pending_action_ticket(run, 0).is_some());
        last = (pending(FIRST), pending(SECOND), s.recovered.waiting.len());
        check_assert_eq!(last, (first, second, waiting));
    }
    Ok(())
}

#[test]
fn launch_replays_tlc() -> TestResult {
    let mut rows = Vec::new();
    for line in include_str!("../../../../../specs/tla/IpcLaunch.rows").lines() {
        let values = line
            .split_whitespace()
            .map(str::parse::<usize>)
            .collect::<Result<Vec<_>, _>>()?;
        rows.push(<[usize; 8]>::try_from(values).map_err(|_| "bad row")?);
    }
    for (fault, count) in [(0, 7), (1, 1), (2, 2), (3, 6)] {
        let trace = rows.get(..count).ok_or("missing transitions")?;
        replay(fault, trace)?;
        rows.drain(..count);
    }
    check_condition!(rows.is_empty());
    Ok(())
}
