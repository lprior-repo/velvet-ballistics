use crate::shard::helpers::timer::with_test_time;
use crate::shard::timer_wheel::TimerEntry;
use proptest::test_runner::{TestCaseError, TestCaseResult};
use std::time::{Duration, Instant};

// The shared wait_then_finish_workflow fixture loads a ten millisecond
// duration, waits at step one, then finishes at step two.
struct WaitFixture {
    runtime: Runtime,
    journal: Arc<VolatileRuntimeJournal>,
    early: Instant,
    deadline: Instant,
}

impl WaitFixture {
    fn start(runs: &[RunId]) -> Result<Self, TestCaseError> {
        let origin = Instant::now();
        let offset = |ms| {
            origin
                .checked_add(Duration::from_millis(ms))
                .ok_or_else(|| TestCaseError::fail("virtual time overflow"))
        };
        let early = offset(9)?;
        let deadline = offset(10)?;
        let journal = Arc::new(VolatileRuntimeJournal::new());
        let mut runtime = Runtime::new(NonZeroUsize::MIN, runtime_config(), journal.clone())?;
        with_test_time(origin, Some(1_000), || -> TestCaseResult {
            for &run in runs {
                let workflow = wait_then_finish_workflow()
                    .ok_or_else(|| TestCaseError::fail("invalid wait workflow"))?;
                runtime.submit_compiled(run, workflow)?;
                proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
                let expected = TimerEntry {
                    run,
                    generation: 1,
                    deadline,
                    kind: PendingTimerKind::Wait,
                };
                proptest::prop_assert_eq!(runtime.capture_timer_entry(run), Ok(expected));
            }
            Ok(())
        })?;
        Ok(Self {
            runtime,
            journal,
            early,
            deadline,
        })
    }

    fn resolved(&self) -> crate::RuntimeResult<Vec<(RunId, StepIdx)>> {
        Ok(self
            .journal
            .snapshot()?
            .into_iter()
            .filter_map(|event| match event {
                RuntimeJournalEvent::WaitResolved { run, step } => Some((run, step)),
                _ => None,
            })
            .collect())
    }
}

#[test]
fn timer_dst_equal_deadlines_expire_in_run_order() -> TestCaseResult {
    let high = RunId::new(92);
    let low = RunId::new(17);
    // AdmittedTimers breaks ties by run ID, unlike the standalone TimerWheel.
    let mut fixture = WaitFixture::start(&[high, low])?;
    let later = fixture.runtime.capture_timer_entry(high)?;
    let before = fixture.journal.snapshot()?;
    with_test_time(fixture.early, Some(1_009), || -> TestCaseResult {
        proptest::prop_assert_eq!(fixture.runtime.tick_all(), Ok(true));
        proptest::prop_assert_eq!(fixture.journal.snapshot()?, before);
        Ok(())
    })?;
    with_test_time(fixture.deadline, Some(1_010), || {
        let step = StepIdx::new(1);
        proptest::prop_assert_eq!(fixture.runtime.tick_all(), Ok(true));
        proptest::prop_assert_eq!(fixture.resolved()?, vec![(low, step)]);
        proptest::prop_assert_eq!(fixture.runtime.counters_snapshot().runs_completed, 1);
        proptest::prop_assert_eq!(fixture.runtime.capture_timer_entry(high), Ok(later));
        proptest::prop_assert_eq!(fixture.runtime.tick_all(), Ok(true));
        proptest::prop_assert_eq!(fixture.resolved()?, vec![(low, step), (high, step)]);
        proptest::prop_assert_eq!(fixture.runtime.counters_snapshot().runs_completed, 2);
        let completed = fixture.journal.snapshot()?;
        proptest::prop_assert_eq!(fixture.runtime.tick_all(), Ok(true));
        proptest::prop_assert_eq!(fixture.journal.snapshot()?, completed);
        Ok(())
    })
}

#[test]
fn timer_dst_early_and_stale_fires_preserve_authority() -> TestCaseResult {
    let run = RunId::new(39);
    let mut fixture = WaitFixture::start(&[run])?;
    let entry = fixture.runtime.capture_timer_entry(run)?;
    let before = fixture.journal.snapshot()?;
    with_test_time(fixture.early, Some(1_009), || -> TestCaseResult {
        // Enqueue checks identity. Dispatch separately checks that time is due.
        fixture.runtime.timer_entry_fired(entry)?;
        proptest::prop_assert_eq!(
            fixture.runtime.tick_all(),
            Err(RuntimeError::InvalidTimerFire)
        );
        proptest::prop_assert_eq!(fixture.runtime.capture_timer_entry(run), Ok(entry));
        proptest::prop_assert_eq!(fixture.journal.snapshot()?, before.clone());
        Ok(())
    })?;
    with_test_time(fixture.deadline, Some(1_010), || {
        for stale in [
            TimerEntry {
                generation: 0,
                ..entry
            },
            TimerEntry {
                deadline: fixture.early,
                ..entry
            },
            TimerEntry {
                kind: PendingTimerKind::Ask,
                ..entry
            },
        ] {
            proptest::prop_assert_eq!(
                fixture.runtime.timer_entry_fired(stale),
                Err(RuntimeError::InvalidTimerFire)
            );
        }
        proptest::prop_assert_eq!(fixture.runtime.capture_timer_entry(run), Ok(entry));
        proptest::prop_assert_eq!(fixture.journal.snapshot()?, before);
        fixture.runtime.timer_entry_fired(entry)?;
        proptest::prop_assert_eq!(fixture.runtime.tick_all(), Ok(true));
        proptest::prop_assert_eq!(
            fixture.runtime.timer_entry_fired(entry),
            Err(RuntimeError::InvalidTimerFire)
        );
        proptest::prop_assert_eq!(fixture.resolved()?, vec![(run, StepIdx::new(1))]);
        proptest::prop_assert_eq!(fixture.runtime.counters_snapshot().runs_completed, 1);
        Ok(())
    })
}

#[test]
fn timer_dst_deadline_cancel_precedes_automatic_expiry() -> TestCaseResult {
    let run = RunId::new(57);
    for cancel_first in [true, false] {
        let mut fixture = WaitFixture::start(&[run])?;
        let entry = fixture.runtime.capture_timer_entry(run)?;
        with_test_time(fixture.deadline, Some(1_010), || -> TestCaseResult {
            if !cancel_first {
                proptest::prop_assert_eq!(fixture.runtime.tick_all(), Ok(true));
            }
            fixture.runtime.cancel_run(run)?;
            proptest::prop_assert_eq!(fixture.runtime.tick_all(), Ok(true));
            proptest::prop_assert_eq!(
                fixture.runtime.timer_entry_fired(entry),
                Err(RuntimeError::InvalidTimerFire)
            );
            proptest::prop_assert_eq!(fixture.runtime.tick_all(), Ok(true));
            let counters = fixture.runtime.counters_snapshot();
            let expected = if cancel_first { (0, 1) } else { (1, 0) };
            proptest::prop_assert_eq!((counters.runs_completed, counters.runs_failed), expected);
            let resolutions = if cancel_first {
                vec![]
            } else {
                vec![(run, StepIdx::new(1))]
            };
            proptest::prop_assert_eq!(fixture.resolved()?, resolutions);
            Ok(())
        })?;
    }
    Ok(())
}

// Move before admission, then evict the cancelled run's terminal record.
// The next submission returns to the home shard at the very same instant.
#[test]
fn migrated_timer_dst_rejects_prior_owner() -> TestCaseResult {
    use proptest::prop_assert_eq;
    with_test_time(Instant::now(), Some(1_000), || {
        let config = ShardConfig {
            max_active_runs: 1,
            ..runtime_config()
        };
        let shards = NonZeroUsize::new(2).ok_or_else(|| TestCaseError::fail("two shards"))?;
        let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shards, config)?;
        let workflow = wait_then_finish_workflow().ok_or_else(|| TestCaseError::fail("wait"))?;
        let run = RunId::new(64);
        runtime.submit_compiled(run, workflow.clone())?;
        prop_assert_eq!(
            runtime.tick_shard(0, ShardDirective::Migrate { target: 1 }),
            Ok(false)
        );
        prop_assert_eq!(runtime.tick_all(), Ok(true));
        let old = runtime.capture_timer_entry(run)?;
        prop_assert_eq!(runtime.shard_status(1)?.active_runs, 1);
        runtime.cancel_run(run)?;
        prop_assert_eq!(runtime.tick_all(), Ok(true));
        let other = RunId::new(65);
        runtime.submit_compiled(other, workflow.clone())?;
        prop_assert_eq!(runtime.tick_all(), Ok(true));
        runtime.cancel_run(other)?;
        prop_assert_eq!(runtime.tick_all(), Ok(true));
        runtime.submit_compiled(run, workflow)?;
        prop_assert_eq!(runtime.tick_all(), Ok(true));
        prop_assert_eq!(runtime.shard_status(0)?.active_runs, 1);
        let fresh = runtime.capture_timer_entry(run)?;
        prop_assert_eq!(fresh.deadline, old.deadline);
        prop_assert_eq!(
            runtime.timer_entry_fired(old),
            Err(RuntimeError::InvalidTimerFire)
        );
        prop_assert_eq!(runtime.capture_timer_entry(run)?, fresh);
        with_test_time(fresh.deadline, Some(1_010), || {
            runtime.timer_entry_fired(fresh)?;
            prop_assert_eq!(runtime.tick_all(), Ok(true));
            prop_assert_eq!(runtime.counters_snapshot().runs_completed, 1);
            Ok(())
        })
    })
}

#[test]
fn timer_dst_manual_exhaustion_is_local() -> TestCaseResult {
    use proptest::prop_assert_eq;
    let run = RunId::new(17);
    let peer = RunId::new(18);
    let mut fixture = WaitFixture::start(&[run, peer, RunId::new(20), RunId::new(21)])?;
    let shard = fixture.runtime.shard_for_run_mut(run)?;
    let old = shard
        .pending_timer_get(run)
        .ok_or_else(|| TestCaseError::fail("timer"))?;
    let max = crate::shard::PendingTimer {
        generation: u64::MAX,
        ..old
    };
    prop_assert_eq!(shard.pending_timer_insert(run, max)?, Some(old));
    prop_assert_eq!(shard.pending_timer_remove(run), Some(max));
    prop_assert_eq!(shard.next_pending_timer_generation(run), None);
    prop_assert_eq!(shard.next_pending_timer_generation(peer), Some(2));
    let absent = RunId::new(19);
    prop_assert_eq!(
        shard.pending_timer_insert(absent, max),
        Err(RuntimeError::RunNotFound)
    );
    prop_assert_eq!(shard.next_pending_timer_generation(absent), Some(2));
    let jump = crate::shard::PendingTimer {
        generation: 100,
        ..old
    };
    prop_assert_eq!(shard.pending_timer_insert(peer, jump)?, Some(old));
    let replacement = crate::shard::PendingTimer {
        generation: 101,
        ..old
    };
    prop_assert_eq!(
        shard.install_scheduled_timer(peer, replacement)?,
        Some(jump)
    );
    // With all four manual slots occupied, a missing run must still be
    // rejected before attempting a capacity reservation.
    for other in [RunId::new(20), RunId::new(21)] {
        prop_assert_eq!(shard.pending_timer_insert(other, max)?, Some(old));
    }
    prop_assert_eq!(
        shard.pending_timer_insert(absent, max),
        Err(RuntimeError::RunNotFound)
    );
    shard.clear_pending_timers();
    prop_assert_eq!(shard.next_pending_timer_generation(peer), Some(102));
    prop_assert_eq!(shard.next_pending_timer_generation(absent), Some(2));
    Ok(())
}
