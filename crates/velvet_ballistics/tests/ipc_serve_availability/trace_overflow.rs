//! VB-045: independent clients must see the same retained trace after overflow.
use super::{
    FjallJournal, IpcClient, IpcCommand, IpcPayload, Reply, Server, TestResult, ask, chain, submit,
    until,
};
use vb_core::RunId;
use vb_ipc::{IpcTraceEvent, IpcTraceEventKind, SubmitRunPayload};

fn stats(
    client: &mut IpcClient,
    run_id: RunId,
    from_sequence: u64,
) -> TestResult<(Vec<IpcTraceEvent>, u64)> {
    let payload = IpcPayload::ListEventsWithStats {
        run_id,
        from_sequence,
    };
    let reply = ask(client, IpcCommand::ListEventsWithStats, &payload)?;
    let Reply::EventsWithStats { events, dropped } = reply else {
        return Err(format!("{reply:?}").into());
    };
    Ok((events, dropped))
}
fn finished(client: &mut IpcClient, run: RunId) -> TestResult<(Vec<IpcTraceEvent>, u64)> {
    until(|| {
        let (events, dropped) = stats(client, run, 0)?;
        Ok(events
            .last()
            .is_some_and(|e| e.kind == IpcTraceEventKind::RunFinished { run })
            .then_some((events, dropped)))
    })
}
fn check_window(
    client: &mut IpcClient,
    run_id: RunId,
    from_sequence: u64,
    expected: &[IpcTraceEvent],
    lost: u64,
) -> TestResult {
    let payload = IpcPayload::ListEvents {
        run_id,
        from_sequence,
    };
    let reply = ask(client, IpcCommand::ListEvents, &payload)?;
    let Reply::Events { events } = reply else {
        return Err(format!("{reply:?}").into());
    };
    check_assert_eq!(events, expected, "legacy {run_id:?} cursor {from_sequence}");
    let (with_stats, dropped) = stats(client, run_id, from_sequence)?;
    check_assert_eq!(dropped, lost, "{run_id:?} cursor {from_sequence}");
    check_assert_eq!(
        with_stats,
        expected,
        "stats {run_id:?} cursor {from_sequence}"
    );
    Ok(())
}

// Each set emits two events. The finish emits two more. Only fresh
// submissions (not the recovered seed) also emit RunSubmitted.
const STEPS: usize = 300;
const SEED: u64 = 602;
const FRESH: u64 = 603;
const CAPACITY: u64 = 4096;

fn submit_live(
    a: &mut IpcClient,
    b: &mut IpcClient,
    workflow: vb_core::WorkflowDigest,
    index: u64,
) -> TestResult<Vec<IpcTraceEvent>> {
    let run_id = 100_u64.checked_add(index).ok_or("run id overflow")?;
    let run = RunId::new(run_id);
    let payload = IpcPayload::SubmitRun(SubmitRunPayload {
        run_id: run,
        workflow,
        input: vec![],
    });
    check_assert_eq!(
        ask(a, IpcCommand::SubmitRun, &payload)?,
        Reply::AcceptedRun { run_id }
    );
    let (events, dropped) = finished(b, run)?;
    let start = index
        .checked_mul(FRESH)
        .and_then(|offset| SEED.checked_add(offset))
        .ok_or("trace start overflow")?;
    let end = start.checked_add(FRESH).ok_or("trace end overflow")?;
    check_assert_eq!(dropped, end.saturating_sub(CAPACITY));
    check_condition!(events.iter().map(|e| e.sequence).eq(start..end));
    check_assert_eq!(
        events.first().ok_or("missing admission")?.kind,
        IpcTraceEventKind::RunSubmitted { run }
    );
    Ok(events)
}

fn check_edges(
    client: &mut IpcClient,
    seed: RunId,
    old: &[IpcTraceEvent],
    new: &[IpcTraceEvent],
) -> TestResult {
    // 4,823 events: first 727 gone, including seed and 125 from run 100.
    let retained = old.get(125..).ok_or("short first run")?;
    check_assert_eq!(retained.first().ok_or("oldest")?.sequence, 727);
    let terminal = new.last().ok_or("newest")?;
    check_assert_eq!(terminal.sequence, 4822);
    check_window(client, seed, 0, &[], 727)?;
    let first = RunId::new(100);
    check_window(client, first, 0, retained, 727)?;
    check_window(client, first, 727, retained, 727)?;
    let last = RunId::new(106);
    check_window(client, last, 0, new, 727)?;
    check_window(client, last, 4822, std::slice::from_ref(terminal), 727)?;
    check_window(client, last, 4823, &[], 727)
}

#[test]
fn both_clients_see_exact_trace_window_after_overflow() -> TestResult {
    let dir = tempfile::tempdir()?;
    submit(dir.path(), &chain(STEPS), "journaled")?;
    let headers = FjallJournal::open(dir.path().join("db"), None)?.run_headers()?;
    let [seed] = headers.as_slice() else {
        return Err("expected seed".into());
    };
    let server = Server::start(dir.path(), "overflow")?;
    let mut a = server.client()?;
    let mut b = server.client()?;
    let (events, dropped) = finished(&mut a, seed.run)?;
    check_assert_eq!(dropped, 0);
    check_condition!(events.iter().map(|e| e.sequence).eq(0..SEED));
    let first = submit_live(&mut a, &mut b, seed.compiled_digest, 0)?;
    for index in 1..6 {
        submit_live(&mut a, &mut b, seed.compiled_digest, index)?;
    }
    check_window(
        &mut a,
        seed.run,
        0,
        events.get(124..).ok_or("short seed")?,
        124,
    )?;
    let last = submit_live(&mut a, &mut b, seed.compiled_digest, 6)?;
    check_edges(&mut a, seed.run, &first, &last)?;
    check_edges(&mut b, seed.run, &first, &last)
}
