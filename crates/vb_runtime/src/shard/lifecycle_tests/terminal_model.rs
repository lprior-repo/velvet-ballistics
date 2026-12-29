use super::{
    RunId, RuntimeError, RuntimeJournalEvent as Event, Shard, SlotIdx, SlotValue, StopJournal,
    TraceEvent, require_workflow, small_config, submit_run, suspended_workflow, wait_workflow,
};
use crate::journal::VolatileRuntimeJournal;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;
type Row = [&'static str; 8];

/// What the run waits for, whatever else is the matter.
fn kind(source: &str) -> &str {
    let source = source.strip_suffix("Crowded").unwrap_or(source);
    source.strip_suffix("Full").unwrap_or(source)
}

fn execute(shard: &mut Shard, journal: &StopJournal, run: RunId, row: Row) -> Check {
    let [source, op, io, result, offered, accepted, after, trace] = row;
    let source = kind(source);
    let ticket = shard.pending_action_get(run);
    let timer = shard.pending_timer_get(run);
    let frame = shard.run_state_get(run).cloned();
    let seq = shard.journal_sequence_for(run);
    let mut events = journal.accepted.snapshot()?;
    let mut history = shard
        .trace_ring()
        .snapshot_for_run(run, shard.trace_ring().capacity());
    let before = shard.counters().snapshot();
    let quota = shard.usage_snapshot();
    check_assert_eq!(ticket.is_some(), matches!(source, "Action" | "Foreign"));
    check_assert_eq!(timer.is_some(), source == "Timer");
    check_assert_eq!(
        frame.is_some(),
        matches!(source, "Action" | "Foreign" | "Timer")
    );
    check_assert_eq!(shard.terminal_runs_contains(run), source == "Terminal");
    journal.refuse.store(io == "Refuse", Ordering::Relaxed);
    let reason = Some(String::from("operator stop"));
    let actual = match op {
        "Cancel" => shard.handle_cancel(run, reason.clone()),
        "Kill" => shard.handle_kill(run, reason.clone()),
        _ => return Err(op.into()),
    };
    let observed = match actual {
        Ok(()) => "Ok",
        Err(RuntimeError::RunNotFound) => "NotFound",
        Err(RuntimeError::InvalidActionCompletion) => "WrongTicket",
        Err(RuntimeError::EncodeFailed) => "EncodeFailed",
        Err(RuntimeError::ActiveRunCapacityExceeded { capacity: 4 }) => "Crowded",
        Err(RuntimeError::UnsupportedOperation {
            operation: "test_cancel_kill_refusal",
        }) => "JournalError",
        Err(error) => return Err(error.into()),
    };
    check_assert_eq!(observed, result, "{row:?}");
    let decode = |code: &str| -> Check<Vec<Event>> {
        if code == "-" {
            return Ok(Vec::new());
        }
        code.split(',')
            .map(|name| {
                Ok(match name {
                    "Abandoned" => Event::ActionAbandoned {
                        ticket: ticket.ok_or("no ticket")?,
                    },
                    "Cancel" => Event::RunCancelled {
                        run,
                        reason: reason.clone(),
                        attempt: 1,
                    },
                    "Kill" => Event::RunKilled { run, attempt: 1 },
                    _ => return Err(format!("unknown row {name}").into()),
                })
            })
            .collect()
    };
    let expected = if offered == "-" {
        None
    } else {
        Some((decode(offered)?, seq))
    };
    check_assert_eq!(
        journal
            .attempted
            .lock()
            .map_err(|_| "poisoned stop journal")?
            .take(),
        expected,
        "{row:?}"
    );
    events.extend(decode(accepted)?);
    check_assert_eq!(journal.accepted.snapshot()?, events, "{row:?}");
    match trace {
        "-" => (),
        "Cancel" => history.push(TraceEvent::RunCancelled { run }),
        "Kill" => history.push(TraceEvent::RunKilled { run }),
        _ => return Err(trace.into()),
    }
    check_assert_eq!(
        shard
            .trace_ring()
            .snapshot_for_run(run, shard.trace_ring().capacity()),
        history
    );
    check_assert_eq!(shard.terminal_runs_contains(run), after == "Terminal");
    check_condition!(!shard.checked_out_run_contains(run));
    if accepted == "-" {
        check_assert_eq!(shard.run_state_get(run), frame.as_ref());
        check_assert_eq!(shard.pending_timer_get(run), timer);
        check_assert_eq!(shard.pending_action_get(run), ticket);
        check_assert_eq!(shard.counters().snapshot(), before);
        check_assert_eq!(shard.usage_snapshot(), quota);
        check_assert_eq!(shard.journal_sequence_for(run), seq);
    } else {
        check_condition!(shard.run_state_get(run).is_none());
        check_condition!(shard.pending_timer_get(run).is_none());
        check_condition!(shard.pending_action_get(run).is_none());
        check_condition!(shard.runtime_state_get(run).is_none());
        check_assert_eq!(
            shard.counters().snapshot().runs_failed,
            before.runs_failed + 1
        );
        check_condition!(shard.journal_seq_get(run).is_none());
        if let Some(ticket) = ticket {
            check_assert_eq!(
                shard.require_pending_action_ownership(ticket),
                Err(RuntimeError::RunNotFound)
            );
        }
    }
    Ok(())
}

#[test]
fn terminal_model_replays_tlc_stop_outcomes() -> Check {
    let mut rows: Vec<Row> = Vec::new();
    let mut keys = std::collections::BTreeSet::new();
    for line in include_str!("../../../tests/fixtures/terminal_commands.txt").lines() {
        let row: Row = line
            .split('|')
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| line)?;
        check_condition!(keys.insert((row[0], row[1], row[2])));
        rows.push(row);
    }
    check_assert_eq!(keys.len(), 25);
    rows.retain(|row| row[1] != "Restart");
    let run = RunId::new(50901);
    let mut pairs = 0;
    for first in &rows {
        for second in rows.iter().filter(|r| r[0] == first[6]) {
            let journal = Arc::new(StopJournal {
                accepted: VolatileRuntimeJournal::new(),
                attempted: Mutex::new(None),
                refuse: AtomicBool::new(false),
            });
            let mut shard = Shard::new_with_journal(small_config(), journal.clone())?;
            match kind(first[0]) {
                "Missing" => (),
                "Terminal" => {
                    shard.checked_out_run_insert(run)?;
                    shard.terminal_runs_insert(run)?;
                }
                "Timer" => submit_run(
                    &mut shard,
                    run,
                    require_workflow("timer", wait_workflow())?,
                    &[],
                ),
                source @ ("Action" | "Foreign") => {
                    submit_run(
                        &mut shard,
                        run,
                        require_workflow("action", suspended_workflow())?,
                        &[(SlotIdx::ZERO, SlotValue::I64(0))],
                    );
                    if source == "Foreign" {
                        let mut ticket = shard.pending_action_get(run).ok_or("missing action")?;
                        ticket.run = RunId::new(50902);
                        shard.pending_action_insert(run, ticket)?;
                    }
                }
                _ => return Err(first[0].into()),
            }
            if first[0].ends_with("Full") {
                shard
                    .run_state_get_mut(run)
                    .ok_or("missing full run")?
                    .journal_bytes_written = u64::MAX;
            }
            if first[0].ends_with("Crowded") {
                for other in 50_910..50_914 {
                    shard.checked_out_run_insert(RunId::new(other))?;
                }
            }
            execute(&mut shard, &journal, run, *first)?;
            execute(&mut shard, &journal, run, *second)?;
            pairs += 1;
        }
    }
    check_assert_eq!(pairs, 52);
    Ok(())
}
