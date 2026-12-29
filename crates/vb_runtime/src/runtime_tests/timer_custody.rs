use crate::shard::{helpers::timer::with_test_time, timer_wheel::TimerEntry};
use std::time::{Duration, Instant};

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;
const RUN: RunId = RunId::new(2);
const PEER: RunId = RunId::new(1);

fn delta(events: &[RuntimeJournalEvent]) -> Check<String> {
    use RuntimeJournalEvent as E;
    let Some(first) = events.first() else {
        return Ok("-".into());
    };
    let mut text = first.run_id().get().to_string();
    for event in events {
        check_assert_eq!(first.run_id(), event.run_id());
        text.push(match event {
            E::RunSubmitted { .. } => 'A',
            E::RunAdmission { .. } => 'D',
            E::RunBudgetOrigin {
                started_millis: 1000,
                ..
            } => 'O',
            E::StepStarted {
                step, attempt: 1, ..
            } => char::from_digit(u32::from(step.get()), 10).ok_or("step")?,
            E::SlotWritten {
                slot: SlotIdx::ZERO,
                value,
                ..
            } if postcard::from_bytes::<SlotValue>(value)? == SlotValue::I64(10) => 'W',
            E::StepSucceeded {
                step,
                output: SlotIdx::ZERO,
                attempt: 1,
                ..
            } if step.get() == if text.ends_with('W') { 0 } else { 2 } => 'P',
            E::WaitScheduled { step, .. } if step.get() == 1 => 'U',
            E::WaitResolved { step, .. } if step.get() == 1 => 'R',
            E::RunFinished {
                result: SlotIdx::ZERO,
                attempt: 1,
                ..
            } => 'F',
            E::RunCancelled {
                reason: None,
                attempt: 1,
                ..
            } => 'C',
            _ => return Err(format!("unexpected timer event {event:?}").into()),
        });
    }
    Ok(text)
}

fn replay(case: &str, rows: &[&str]) -> Check {
    let origin = Instant::now();
    let deadline = origin + Duration::from_millis(10);
    let token = TimerEntry {
        run: RUN,
        generation: 1_u64 << 63,
        kind: PendingTimerKind::Wait,
        deadline,
    };
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let config = ShardConfig {
        command_queue_capacity: 1,
        ..runtime_config()
    };
    let mut runtime = Runtime::new(
        NonZeroUsize::new(2).ok_or("shards")?,
        config,
        journal.clone(),
    )?;
    let workflow = wait_then_finish_workflow().ok_or("wait")?;
    with_test_time(origin, Some(1000), || {
        runtime.submit_compiled(RUN, workflow.clone())
    })?;
    let mut history = Vec::new();
    let mut ms = 0;
    for (index, row) in rows.iter().enumerate() {
        let op = row.split('|').nth(2).ok_or("operation")?;
        ms = match op {
            "Due" | "Cancel" => 10,
            "Early" => 9,
            _ => ms,
        };
        let result = with_test_time(
            origin + Duration::from_millis(ms),
            Some(1000 + ms),
            || -> Check<_> {
                Ok(match op {
                    "Move" | "FullMove" => {
                        runtime.tick_shard(0, ShardDirective::Migrate { target: 1 })
                    }
                    "RefuseMove" => runtime.tick_shard(1, ShardDirective::Migrate { target: 0 }),
                    "Start" | "Due" | "Early" => runtime.tick_shard(1, ShardDirective::Continue),
                    "Peer" => runtime
                        .submit_compiled(PEER, workflow.clone())
                        .map(|()| true),
                    "Cancel" => runtime.cancel_run(RUN).map(|()| true),
                    "Fire" | "FullFire" => runtime.timer_entry_fired(token).map(|()| true),
                    "Stale" => runtime
                        .timer_entry_fired(TimerEntry {
                            generation: if ms == 0 { 1 } else { token.generation },
                            ..token
                        })
                        .map(|()| true),
                    _ => return Err(op.to_owned().into()),
                })
            },
        )?;
        let outcome = match result {
            Ok(true) => "Ok",
            Ok(false) if op == "Move" => "Moved",
            Err(RuntimeError::QueueFull) => "Full",
            Err(RuntimeError::InvalidTimerFire) => "Invalid",
            Err(RuntimeError::UnsupportedOperation {
                operation: "migrate_source_run_owned",
            }) => "Owned",
            other => return Err(format!("{row}: {other:?}").into()),
        };
        let next = journal.snapshot()?;
        let changes = delta(
            next.strip_prefix(history.as_slice())
                .ok_or("journal rewritten")?,
        )?;
        history = next;
        let [home, dest] = runtime.shards.as_slice() else {
            return Err("two shards".into());
        };
        let mut timers = String::new();
        let mut terminal = String::new();
        for run in [PEER, RUN] {
            check_condition!(!home.run_state_contains(run));
            check_assert_eq!(home.timer_entry(run), None);
            let timer = dest.timer_entry(run);
            if let Some(entry) = timer {
                check_assert_eq!(entry, TimerEntry { run, ..token });
            }
            check_assert_eq!(dest.run_state_contains(run), timer.is_some());
            timers.push(if timer.is_some() { '1' } else { '0' });
            terminal.push(
                if history
                    .iter()
                    .any(|e| matches!(e, RuntimeJournalEvent::RunFinished {run: r,..} if *r == run))
                {
                    '1'
                } else {
                    '0'
                },
            );
        }
        let failed = runtime.counters_snapshot().runs_failed;
        let actual = format!(
            "{case}|{}|{op}|{outcome}|{}{}|{timers}|{terminal}{failed}|{changes}",
            index + 1,
            home.command_queue_len(),
            dest.command_queue_len()
        );
        check_assert_eq!(actual.as_str(), *row, "{case}: {op}");
    }
    Ok(())
}

#[test]
fn timer_custody_replays_tlc_migration() -> Check {
    let rows = include_str!("../../tests/fixtures/timer_custody.txt")
        .lines()
        .collect::<Vec<_>>();
    let mut schedules = rows.chunk_by(|a, b| a.split('|').next() == b.split('|').next());
    for (case, count) in [("Cancel", 7), ("Fire", 6), ("Stale", 7), ("Start", 8)] {
        let entries = schedules.next().ok_or(case)?;
        check_assert_eq!(entries.len(), count);
        replay(case, entries)?;
    }
    check_condition!(schedules.next().is_none());
    Ok(())
}
