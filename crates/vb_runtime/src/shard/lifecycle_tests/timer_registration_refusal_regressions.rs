struct TimerScheduleFailsOnce {
    inner: std::sync::Arc<crate::journal::VolatileRuntimeJournal>,
    armed: std::sync::atomic::AtomicBool,
}

impl TimerScheduleFailsOnce {
    fn refuse(&self, events: &[RuntimeJournalEvent]) -> crate::RuntimeResult<()> {
        if events.iter().any(|event| {
            matches!(
                event,
                RuntimeJournalEvent::WaitScheduled { .. }
                    | RuntimeJournalEvent::AskScheduled { .. }
            )
        }) && self.armed.swap(false, std::sync::atomic::Ordering::SeqCst)
        {
            return Err(RuntimeError::StorageJournalAppend {
                source: std::sync::Arc::new(vb_storage::JournalError::WriteLockPoisoned),
            });
        }
        Ok(())
    }
}

impl crate::journal::RuntimeJournal for TimerScheduleFailsOnce {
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
fn private_timer_registration_append_refusal_preserves_old_and_peer_then_retries_once()
-> proptest::test_runner::TestCaseResult {
    let origin = std::time::Instant::now();
    crate::shard::helpers::timer::with_test_time(origin, Some(1_000), || {
        retry_timer_registration_at(origin)
    })
}

fn retry_timer_registration_at(
    origin: std::time::Instant,
) -> proptest::test_runner::TestCaseResult {
    use crate::shard::helpers::timer::with_test_time;

    let target = RunId::new(86_100);
    let peer = RunId::new(86_101);
    let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
    let wrapper = std::sync::Arc::new(TimerScheduleFailsOnce {
        inner: journal.clone(),
        armed: std::sync::atomic::AtomicBool::new(false),
    });
    let mut shard = Shard::new_with_journal(small_config(), wrapper.clone())?;
    let future = origin
        .checked_add(std::time::Duration::from_secs(86_400))
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("shared future deadline"))?;
    let early = origin
        .checked_add(std::time::Duration::from_millis(9))
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("early tick"))?;
    let due = origin
        .checked_add(std::time::Duration::from_millis(10))
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("wait deadline"))?;
    for run in [target, peer] {
        timer_due_regression_submit_wait(&mut shard, run)?;
        proptest::prop_assert_eq!(
            shard.timer_entry(run).map(|timer| timer.deadline),
            Some(due)
        );
        timer_due_regression_set_deadline(&mut shard, run, future)?;
    }
    let before = [target, peer]
        .into_iter()
        .map(|run| {
            Ok((
                run,
                authority_snapshot(&shard, run, &journal)?,
                shard.timer_entry(run),
                shard.runtime_state_get(run),
                shard.journal_seq_get(run),
            ))
        })
        .collect::<Result<Vec<_>, String>>()
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let target_timer = shard
        .pending_timer_get(target)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("target timer"))?;
    let peer_timer = shard
        .pending_timer_get(peer)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("peer timer"))?;
    let target_token = shard
        .timer_entry(target)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("target token"))?;
    let peer_token = shard
        .timer_entry(peer)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("peer token"))?;
    wrapper
        .armed
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let state = shard.take_run_state(target)?;
    proptest::prop_assert!(
        matches!(shard.await_timer(target, state, PendingTimerKind::Wait),
        Err(RuntimeError::StorageJournalAppend { source })
            if matches!(source.as_ref(), vb_storage::JournalError::WriteLockPoisoned)),
        "assertion failed: {}",
        stringify!(
            matches!(shard.await_timer(target, state, PendingTimerKind::Wait),
        Err(RuntimeError::StorageJournalAppend { source })
            if matches!(source.as_ref(), vb_storage::JournalError::WriteLockPoisoned))
        )
    );
    proptest::prop_assert!(!shard.checked_out_run_contains(target));
    proptest::prop_assert_eq!(
        shard.run_aggregate.pending_timer_due_peek(future),
        Some(target_token)
    );
    for (run, snapshot, token, status, sequence) in &before {
        proptest::prop_assert_eq!(
            &authority_snapshot(&shard, *run, &journal)
                .map_err(proptest::test_runner::TestCaseError::fail)?,
            snapshot
        );
        proptest::prop_assert_eq!(shard.timer_entry(*run), *token);
        proptest::prop_assert_eq!(shard.runtime_state_get(*run), *status);
        proptest::prop_assert_eq!(shard.journal_seq_get(*run), *sequence);
    }
    proptest::prop_assert_eq!(shard.pending_timer_get(target), Some(target_timer));
    proptest::prop_assert_eq!(shard.pending_timer_get(peer), Some(peer_timer));
    let state = shard.take_run_state(target)?;
    shard.await_timer(target, state, PendingTimerKind::Wait)?;
    let replacement = shard
        .pending_timer_get(target)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("replacement timer"))?;
    proptest::prop_assert_eq!(
        replacement.generation,
        target_timer
            .generation
            .checked_add(1)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("next generation"))?
    );
    proptest::prop_assert!(replacement.deadline < future);
    proptest::prop_assert_eq!(
        replacement.deadline,
        due,
        "empty evidence must preserve the wait duration"
    );
    proptest::prop_assert_eq!(shard.pending_timer_count(), 2);
    proptest::prop_assert_eq!(shard.command_queue_len(), 0);
    let before_due = journal.snapshot()?;
    proptest::prop_assert_eq!(
        with_test_time(early, Some(1_009), || shard.tick()),
        Ok(true)
    );
    proptest::prop_assert!(!shard.terminal_runs_contains(target));
    proptest::prop_assert_eq!(shard.pending_timer_get(target), Some(replacement));
    proptest::prop_assert_eq!(shard.pending_timer_get(peer), Some(peer_timer));
    proptest::prop_assert_eq!(journal.snapshot()?, before_due);
    proptest::prop_assert_eq!(with_test_time(due, Some(1_010), || shard.tick()), Ok(true));
    proptest::prop_assert!(shard.terminal_runs_contains(target));
    proptest::prop_assert_eq!(shard.run_state_get(target), None);
    proptest::prop_assert_eq!(shard.pending_timer_get(target), None);
    proptest::prop_assert_eq!(shard.pending_timer_count(), 1);
    proptest::prop_assert_eq!(shard.pending_timer_get(peer), Some(peer_timer));
    let (_, peer_before, _, peer_status, peer_sequence) = before
        .last()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("peer snapshot"))?;
    proptest::prop_assert_eq!(
        shard.run_aggregate.pending_timer_due_peek(future),
        Some(peer_token)
    );
    proptest::prop_assert_eq!(shard.run_state_get(peer), Some(&peer_before.run_state));
    proptest::prop_assert_eq!(shard.runtime_state_get(peer), *peer_status);
    proptest::prop_assert_eq!(shard.journal_seq_get(peer), *peer_sequence);
    let after = journal.snapshot()?;
    proptest::prop_assert_eq!(
        after.get(..peer_before.journal_events.len()),
        Some(peer_before.journal_events.as_slice())
    );
    proptest::prop_assert_eq!(wait_resolution_count(&after, target), 1);
    proptest::prop_assert_eq!(wait_resolution_count(&after, peer), 0);
    let target_schedule_count = |events: &[RuntimeJournalEvent]| {
        events.iter().filter(|event|
        matches!(event, RuntimeJournalEvent::WaitScheduled { run, .. } if *run == target)
    ).count()
    };
    proptest::prop_assert_eq!(
        target_schedule_count(&after),
        target_schedule_count(&peer_before.journal_events)
            .checked_add(1)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("schedule count"))?
    );
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);
    let counters = shard.counters().snapshot();
    let boundary = shard.pending_boundary_snapshot(0, 4);
    proptest::prop_assert_eq!(with_test_time(due, Some(1_010), || shard.tick()), Ok(true));
    proptest::prop_assert_eq!(shard.pending_boundary_snapshot(0, 4), boundary);
    proptest::prop_assert_eq!(shard.counters().snapshot(), counters);
    proptest::prop_assert_eq!(journal.snapshot()?, after);
    Ok(())
}
