struct TimerResolutionFailsOnce {
    inner: std::sync::Arc<crate::journal::VolatileRuntimeJournal>,
    armed: std::sync::atomic::AtomicBool,
    refuse_terminal: bool,
}

impl TimerResolutionFailsOnce {
    fn refuse(&self, events: &[RuntimeJournalEvent]) -> crate::RuntimeResult<()> {
        if events.iter().any(|event| match event {
            RuntimeJournalEvent::RunFailed { .. } => self.refuse_terminal,
            RuntimeJournalEvent::WaitResolved { .. } => !self.refuse_terminal,
            _ => false,
        }) && self.armed.swap(false, std::sync::atomic::Ordering::SeqCst)
        {
            return Err(RuntimeError::StorageJournalAppend {
                source: std::sync::Arc::new(vb_storage::JournalError::WriteLockPoisoned),
            });
        }
        Ok(())
    }
}

impl crate::journal::RuntimeJournal for TimerResolutionFailsOnce {
    fn durability_profile(&self) -> Option<vb_storage::DurabilityProfile> {
        Some(vb_storage::DurabilityProfile::Volatile)
    }

    fn append(&self, event: RuntimeJournalEvent) -> crate::RuntimeResult<()> {
        self.refuse(std::slice::from_ref(&event))?;
        self.inner.append(event)
    }

    fn append_sequenced(
        &self,
        event: RuntimeJournalEvent,
        seq: vb_storage::EventSeq,
    ) -> crate::RuntimeResult<()> {
        self.refuse(std::slice::from_ref(&event))?;
        self.inner.append_sequenced(event, seq)
    }

    fn append_sequenced_batch(
        &self,
        events: &[RuntimeJournalEvent],
        seq: vb_storage::EventSeq,
    ) -> crate::RuntimeResult<()> {
        self.refuse(events)?;
        self.inner.append_sequenced_batch(events, seq)
    }

    fn probe(&self) -> crate::RuntimeResult<()> {
        self.inner.probe()
    }
}

#[test]
fn ask_timeout_terminal_append_refusal_keeps_ticket_and_timer()
-> proptest::test_runner::TestCaseResult {
    assert_ask_timeout_refusal(false)
}

#[test]
fn ask_timeout_budget_fallback_refusal_keeps_ticket_and_timer()
-> proptest::test_runner::TestCaseResult {
    assert_ask_timeout_refusal(true)
}

fn assert_ask_timeout_refusal(budget_exhausted: bool) -> proptest::test_runner::TestCaseResult {
    use crate::shard::helpers::timer::with_test_time;
    use proptest::test_runner::TestCaseError;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };

    let journal = Arc::new(crate::journal::VolatileRuntimeJournal::new());
    let wrapper = Arc::new(TimerResolutionFailsOnce {
        inner: journal.clone(),
        armed: AtomicBool::new(false),
        refuse_terminal: true,
    });
    let mut shard = Shard::new_with_journal(small_config(), wrapper.clone())?;
    let run = RunId::new(84_022);
    let step = StepIdx::new(2);
    let origin = std::time::Instant::now();
    let workflow = ask_workflow().ok_or_else(|| TestCaseError::fail("ask workflow"))?;
    with_test_time(origin, Some(1_000), || {
        submit_timed_ask_fixture(&mut shard, run, workflow)
    })?;
    let mut terminal_events = vec![RuntimeJournalEvent::RunFailed { run, attempt: 1 }];
    if budget_exhausted {
        let state = shard
            .run_state_get_mut(run)
            .ok_or_else(|| TestCaseError::fail("live Ask"))?;
        state.admission = Some(crate::admission::RunAdmission::with_budget(
            state.workflow.digest(),
            run,
            CapabilitySet::empty(),
            vb_core::RuntimePolicy::Relaxed,
            journal_bytes_budget(0),
        ));
    } else {
        terminal_events.insert(0, RuntimeJournalEvent::AskTimedOut { run, step });
    }
    let state = shard
        .run_state_get(run)
        .ok_or_else(|| TestCaseError::fail("live Ask"))?
        .clone();
    let ticket = shard
        .lookup_pending_ask_ticket(run, step)
        .ok_or_else(|| TestCaseError::fail("Ask ticket"))?;
    let timer = shard
        .timer_entry(run)
        .ok_or_else(|| TestCaseError::fail("Ask timer"))?;
    let seq = shard.journal_seq_get(run);
    let runtime_state = shard.runtime_state_get(run);
    let counters = shard.counters().snapshot();
    let boundary = shard.pending_boundary_snapshot(0, 8);
    let prefix = journal.snapshot()?;
    wrapper.armed.store(true, Ordering::SeqCst);
    with_test_time(
        timer.deadline,
        Some(1_010),
        || -> proptest::test_runner::TestCaseResult {
            proptest::prop_assert_eq!(
                shard.tick(),
                Err(RuntimeError::StorageJournalAppend {
                    source: Arc::new(vb_storage::JournalError::WriteLockPoisoned),
                })
            );
            proptest::prop_assert_eq!(shard.run_state_get(run), Some(&state));
            proptest::prop_assert_eq!(shard.runtime_state_get(run), runtime_state);
            proptest::prop_assert_eq!(shard.lookup_pending_ask_ticket(run, step), Some(ticket));
            proptest::prop_assert_eq!(shard.timer_entry(run), Some(timer));
            proptest::prop_assert_eq!(shard.journal_seq_get(run), seq);
            proptest::prop_assert_eq!(shard.counters().snapshot(), counters);
            proptest::prop_assert_eq!(shard.pending_boundary_snapshot(0, 8), boundary);
            let after_refusal = journal.snapshot()?;
            proptest::prop_assert_eq!(after_refusal.as_slice(), prefix.as_slice());
            proptest::prop_assert_eq!(shard.tick(), Ok(true));
            Ok(())
        },
    )?;
    proptest::prop_assert_eq!(shard.lookup_pending_ask_ticket(run, step), None);
    proptest::prop_assert_eq!(shard.timer_entry(run), None);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 1);
    proptest::prop_assert_eq!(journal.snapshot()?, [prefix, terminal_events].concat());
    Ok(())
}

#[test]
fn due_wait_append_refusal_preserves_both_runs_then_retries_exactly_once()
-> proptest::test_runner::TestCaseResult {
    let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
    let wrapper = std::sync::Arc::new(TimerResolutionFailsOnce {
        inner: journal.clone(),
        armed: std::sync::atomic::AtomicBool::new(false),
        refuse_terminal: false,
    });
    let mut shard = Shard::new_with_journal(small_config(), wrapper.clone())?;
    let runs = [RunId::new(84_020), RunId::new(84_021)];
    let due = std::time::Instant::now();
    runs.iter().try_for_each(|run| {
        timer_due_regression_submit_wait(&mut shard, *run)?;
        timer_due_regression_set_deadline(&mut shard, *run, due).map(|_| ())
    })?;
    let before = runs
        .iter()
        .map(|run| {
            Ok((
                shard
                    .run_state_get(*run)
                    .ok_or_else(|| proptest::test_runner::TestCaseError::fail("waiting state"))?
                    .clone(),
                shard.pending_timer_get(*run),
                shard.journal_seq_get(*run),
                shard.runtime_state_get(*run),
            ))
        })
        .collect::<Result<Vec<_>, proptest::test_runner::TestCaseError>>()?;
    let counters = shard.counters().snapshot();
    let events = journal.snapshot()?;
    wrapper
        .armed
        .store(true, std::sync::atomic::Ordering::SeqCst);
    proptest::prop_assert!(
        matches!(shard.tick(), Err(RuntimeError::StorageJournalAppend { source })
        if matches!(source.as_ref(), vb_storage::JournalError::WriteLockPoisoned)),
        "assertion failed: {}",
        stringify!(
            matches!(shard.tick(), Err(RuntimeError::StorageJournalAppend { source })
        if matches!(source.as_ref(), vb_storage::JournalError::WriteLockPoisoned))
        )
    );
    for (run, (state, timer, seq, status)) in runs.iter().zip(before.iter()) {
        proptest::prop_assert_eq!(shard.run_state_get(*run), Some(state));
        proptest::prop_assert_eq!(shard.pending_timer_get(*run), *timer);
        proptest::prop_assert_eq!(shard.journal_seq_get(*run), *seq);
        proptest::prop_assert_eq!(shard.runtime_state_get(*run), *status);
        proptest::prop_assert!(!shard.terminal_runs_contains(*run));
    }
    proptest::prop_assert_eq!(shard.pending_timer_count(), 2);
    proptest::prop_assert_eq!(shard.counters().snapshot(), counters);
    proptest::prop_assert_eq!(journal.snapshot()?, events);
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.pending_timer_count(), 1);
    for (run, (state, timer, seq, status)) in runs.iter().zip(before.iter()) {
        if let Some(survivor) = shard.run_state_get(*run) {
            proptest::prop_assert_eq!(survivor, state);
            proptest::prop_assert_eq!(shard.pending_timer_get(*run), *timer);
            proptest::prop_assert_eq!(shard.journal_seq_get(*run), *seq);
            proptest::prop_assert_eq!(shard.runtime_state_get(*run), *status);
            proptest::prop_assert!(!shard.terminal_runs_contains(*run));
        }
    }
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);
    let resolved = journal.snapshot()?;
    for run in runs {
        proptest::prop_assert!(shard.terminal_runs_contains(run));
        proptest::prop_assert_eq!(shard.run_state_get(run), None);
        proptest::prop_assert_eq!(resolved.iter().filter(|event| matches!(event,
            RuntimeJournalEvent::WaitResolved { run: found, step } if *found == run && *step == StepIdx::new(1))).count(), 1);
    }
    let counters = shard.counters().snapshot();
    proptest::prop_assert_eq!(counters.runs_completed, 2);
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(journal.snapshot()?, resolved);
    proptest::prop_assert_eq!(shard.counters().snapshot(), counters);
    Ok(())
}
