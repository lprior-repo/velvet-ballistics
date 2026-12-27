use vb_storage::JournalEvent as DeadlineRow;

struct SuspendedTimer {
    path: tempfile::TempDir,
    step: StepIdx,
    kind: PendingTimerKind,
}

const DEADLINE_RUN: RunId = RunId::new(84_200);

fn timed_suspension(
    kind: PendingTimerKind,
) -> Result<(CompiledWorkflow, StepIdx), proptest::test_runner::TestCaseError> {
    match kind {
        PendingTimerKind::Wait => timer_wait_workflow().map(|plan| (plan, StepIdx::new(1))),
        PendingTimerKind::Ask => timer_ask_workflow().map(|plan| (plan, StepIdx::new(2))),
    }
    .ok_or_else(|| proptest::test_runner::TestCaseError::fail("timer workflow"))
}

/// Submits one timed wait or ask through a strict runtime on Fjall and leaves the process.
fn suspend_timer(
    kind: PendingTimerKind,
    full: Duration,
    clock: &ColdTimerClock,
) -> Result<SuspendedTimer, proptest::test_runner::TestCaseError> {
    let (workflow, step) = timed_suspension(kind)?;
    let workflow = timed_cold_workflow(workflow, full)?;
    let path = tempfile::tempdir()?;
    clock.at(Duration::ZERO, || {
        let journal = std::sync::Arc::new(vb_storage::FjallJournal::open(path.path(), None)?);
        vb_storage::submit_artifact_with_contracts(
            &journal,
            &workflow,
            vb_core::RuntimePolicy::Strict,
            &[],
        )?;
        let mut live = strict_cold_timer_runtime(journal)?;
        live.submit_direct(DEADLINE_RUN, workflow)?;
        proptest::prop_assert_eq!(live.tick_all(), Ok(true));
        Ok(())
    })?;
    Ok(SuspendedTimer { path, step, kind })
}

/// The same run as a server without durable deadlines journaled it.
fn without_deadline_row(
    timer: SuspendedTimer,
    full: Duration,
) -> Result<SuspendedTimer, proptest::test_runner::TestCaseError> {
    let source = vb_storage::FjallJournal::open(timer.path.path(), None)?;
    let inputs = source
        .run_inputs(DEADLINE_RUN)?
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run inputs"))?;
    let mut rows = source.events_for_run_full(DEADLINE_RUN)?;
    let at = rows
        .iter()
        .position(|row| matches!(row, DeadlineRow::SuspensionDeadlineEvent { .. }))
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("deadline row"))?;
    proptest::prop_assert_eq!(at + 2, rows.len());
    let old_seq = rows.remove(at).seq();
    match rows.last_mut() {
        Some(
            DeadlineRow::WaitScheduledEvent { seq, .. }
            | DeadlineRow::AskScheduledEvent { seq, .. },
        ) => *seq = old_seq,
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "schedule row, got {other:?}"
            )));
        }
    }
    let path = tempfile::tempdir()?;
    let legacy = vb_storage::FjallJournal::open(path.path(), None)?;
    let (workflow, _) = timed_suspension(timer.kind)?;
    vb_storage::submit_artifact_with_contracts(
        &legacy,
        &timed_cold_workflow(workflow, full)?,
        vb_core::RuntimePolicy::Strict,
        &[],
    )?;
    let (admission, rest) = rows
        .split_at_checked(4)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("admission rows"))?;
    legacy.append_runtime_admission_batch(
        admission,
        &inputs,
        vb_storage::DurabilityProfile::Strict,
    )?;
    legacy.append_strict_batch(rest)?;
    Ok(SuspendedTimer { path, ..timer })
}

/// Restarts on the journal at one reading of both clocks. Returns what is left of the timer.
fn left_after_restart(
    timer: &SuspendedTimer,
    instant: std::time::Instant,
    wall_ms: u64,
) -> Result<Duration, proptest::test_runner::TestCaseError> {
    crate::shard::helpers::timer::with_test_time(instant, Some(wall_ms), || {
        let journal = std::sync::Arc::new(vb_storage::FjallJournal::open(timer.path.path(), None)?);
        let mut cold = strict_cold_timer_runtime(journal)?;
        cold.recover_and_resume(DEADLINE_RUN)?;
        proptest::prop_assert_eq!(cold.tick_all(), Ok(true));
        let entry = cold.capture_timer_entry(DEADLINE_RUN)?;
        proptest::prop_assert_eq!((entry.run, entry.kind), (DEADLINE_RUN, timer.kind));
        proptest::prop_assert_eq!(cold.inspect_run_state(DEADLINE_RUN)?.frame.pc(), timer.step);
        Ok(entry.deadline.saturating_duration_since(instant))
    })
}

/// One restart per TLC row: `kind|dated or undated|full|deadline minus wall clock|left`.
#[test]
fn wait_deadline_replays_every_tlc_restart() -> proptest::test_runner::TestCaseResult {
    const ROWS: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/wait_deadline.txt"
    ));
    let clock = ColdTimerClock::now()?;
    let mut suspended = std::collections::BTreeMap::new();
    let mut replayed = 0_usize;
    for row in ROWS.lines() {
        let [kind, dated, full, row_left, left] = row.split('|').collect::<Vec<_>>()[..] else {
            return Err(proptest::test_runner::TestCaseError::fail(row.to_owned()));
        };
        let full = Duration::from_millis(full.parse()?);
        let key = (kind, dated, full);
        if !suspended.contains_key(&key) {
            let timer_kind = match kind {
                "Wait" => PendingTimerKind::Wait,
                "Ask" => PendingTimerKind::Ask,
                other => return Err(proptest::test_runner::TestCaseError::fail(other.to_owned())),
            };
            let timer = suspend_timer(timer_kind, full, &clock)?;
            let timer = match dated {
                "dated" => timer,
                "undated" => without_deadline_row(timer, full)?,
                other => return Err(proptest::test_runner::TestCaseError::fail(other.to_owned())),
            };
            suspended.insert(key, timer);
        }
        let timer = suspended
            .get(&key)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("suspended timer"))?;
        let wall_ms = clock
            .wall_ms
            .checked_add(u64::try_from(full.as_millis())?)
            .and_then(|deadline| deadline.checked_add_signed(-row_left.parse::<i64>().ok()?))
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("restart wall clock"))?;
        let instant = clock.instant_at(Duration::from_secs(1))?;
        proptest::prop_assert_eq!(
            left_after_restart(timer, instant, wall_ms)?,
            Duration::from_millis(left.parse()?),
            "{}",
            row
        );
        replayed += 1;
    }
    proptest::prop_assert_eq!(replayed, 112);
    Ok(())
}

/// A server restarted every 50 minutes still ends a one hour wait after one hour.
#[test]
fn repeated_restarts_do_not_postpone_a_timed_wait_or_ask() -> proptest::test_runner::TestCaseResult
{
    let minutes = |count: u64| Duration::from_secs(count * 60);
    for kind in [PendingTimerKind::Wait, PendingTimerKind::Ask] {
        let clock = ColdTimerClock::now()?;
        let timer = suspend_timer(kind, minutes(60), &clock)?;
        let original = clock.instant_at(minutes(60))?;
        for up_since in [50_u64, 55, 59, 60, 61, 100] {
            let at = minutes(up_since);
            let wall_ms = clock.wall_ms + u64::try_from(at.as_millis())?;
            let now = clock.instant_at(at)?;
            let due = now + left_after_restart(&timer, now, wall_ms)?;
            let late = if up_since <= 60 {
                original + Duration::from_millis(1)
            } else {
                now
            };
            proptest::prop_assert_eq!(due, late, "{:?} restarted at {} min", kind, up_since);
        }
    }
    Ok(())
}
