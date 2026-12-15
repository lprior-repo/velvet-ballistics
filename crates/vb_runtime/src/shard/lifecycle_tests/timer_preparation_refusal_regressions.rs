#[test]
fn timer_preparation_capacity_refusal_restores_checked_out_run_diagnostic()
-> proptest::test_runner::TestCaseResult {
    let run = RunId::new(86_030);
    let (mut shard, journal) = timer_due_regression_fixture(run)?;
    let timer = shard
        .pending_timer_remove(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("initial timer"))?;
    let synthetic = RunId::new(86_031);
    shard.checked_out_run_insert(synthetic)?;
    shard.pending_timer_insert(synthetic, timer)?;
    shard.checked_out_run_remove(synthetic);
    shard.max_active_runs = 1;
    let state = shard
        .run_state_get(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("waiting run"))?
        .clone();
    let status = shard.runtime_state_get(run);
    let timers = shard.pending_timer_clone();
    let sequence = shard.journal_seq_get(run);
    let counters = shard.counters().snapshot();
    let events = journal.snapshot()?;
    let checked_out = shard.take_run_state(run)?;
    proptest::prop_assert!(
        matches!(
            shard.await_timer(run, checked_out, PendingTimerKind::Wait),
            Err(RuntimeError::ActiveRunCapacityExceeded { capacity: 1 })
        ),
        "assertion failed: {}",
        stringify!(matches!(
            shard.await_timer(run, checked_out, PendingTimerKind::Wait),
            Err(RuntimeError::ActiveRunCapacityExceeded { capacity: 1 })
        ))
    );
    proptest::prop_assert_eq!(shard.run_state_get(run), Some(&state));
    proptest::prop_assert!(!shard.checked_out_run_contains(run));
    proptest::prop_assert_eq!(shard.runtime_state_get(run), status);
    proptest::prop_assert_eq!(shard.pending_timer_clone(), timers);
    proptest::prop_assert_eq!(shard.journal_seq_get(run), sequence);
    proptest::prop_assert_eq!(shard.counters().snapshot(), counters);
    proptest::prop_assert_eq!(journal.snapshot()?, events);
    Ok(())
}

#[derive(Clone, Copy)]
enum TimerPreflightDiagnostic {
    AskCapacity,
    SequenceOverflow,
    ChargedBytesOverflow,
}

fn timer_preflight_restoration_diagnostic(
    case: TimerPreflightDiagnostic,
) -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(86_040);
    let (mut shard, journal) = timer_due_regression_fixture(run)?;
    let kind = match case {
        TimerPreflightDiagnostic::AskCapacity => {
            let step = shard
                .run_state_get(run)
                .ok_or_else(|| proptest::test_runner::TestCaseError::fail("waiting run"))?
                .frame
                .pc();
            shard.record_pending_ask_authority(
                RunId::new(86_041),
                step,
                vb_storage::EventSeq::ZERO,
            );
            shard.max_active_runs = 1;
            PendingTimerKind::Ask
        }
        TimerPreflightDiagnostic::SequenceOverflow => {
            shard.seed_journal_sequence(run, vb_storage::EventSeq::new(u64::MAX))?;
            PendingTimerKind::Wait
        }
        TimerPreflightDiagnostic::ChargedBytesOverflow => {
            shard
                .run_state_get_mut(run)
                .ok_or_else(|| proptest::test_runner::TestCaseError::fail("waiting run"))?
                .journal_bytes_written = u64::MAX;
            PendingTimerKind::Wait
        }
    };
    let state = shard
        .run_state_get(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("waiting run"))?
        .clone();
    let status = shard.runtime_state_get(run);
    let timers = shard.pending_timer_clone();
    let authorities = shard.pending_ask_authorities.clone();
    let sequence = shard.journal_seq_get(run);
    let counters = shard.counters().snapshot();
    let events = journal.snapshot()?;
    let checked_out = shard.take_run_state(run)?;
    let result = shard.await_timer(run, checked_out, kind);
    match case {
        TimerPreflightDiagnostic::AskCapacity => proptest::prop_assert!(
            matches!(
                result,
                Err(RuntimeError::ActiveRunCapacityExceeded { capacity: 1 })
            ),
            "assertion failed: {}",
            stringify!(matches!(
                result,
                Err(RuntimeError::ActiveRunCapacityExceeded { capacity: 1 })
            ))
        ),
        TimerPreflightDiagnostic::SequenceOverflow => proptest::prop_assert!(
            matches!(
                result,
                Err(RuntimeError::StorageJournalAppend { source })
                    if matches!(source.as_ref(), vb_storage::JournalError::SequenceOverflow)
            ),
            "assertion failed: {}",
            stringify!(matches!(
                result,
                Err(RuntimeError::StorageJournalAppend { source })
                    if matches!(source.as_ref(), vb_storage::JournalError::SequenceOverflow)
            ))
        ),
        TimerPreflightDiagnostic::ChargedBytesOverflow => {
            proptest::prop_assert!(matches!(result, Err(RuntimeError::EncodeFailed)));
        }
    }
    proptest::prop_assert_eq!(shard.run_state_get(run), Some(&state));
    proptest::prop_assert!(!shard.checked_out_run_contains(run));
    proptest::prop_assert_eq!(shard.runtime_state_get(run), status);
    proptest::prop_assert_eq!(shard.pending_timer_clone(), timers);
    proptest::prop_assert_eq!(&shard.pending_ask_authorities, &authorities);
    proptest::prop_assert_eq!(shard.journal_seq_get(run), sequence);
    proptest::prop_assert_eq!(shard.counters().snapshot(), counters);
    proptest::prop_assert_eq!(journal.snapshot()?, events);
    Ok(())
}

#[test]
fn timer_ask_capacity_refusal_restores_owned_state_diagnostic()
-> proptest::test_runner::TestCaseResult {
    timer_preflight_restoration_diagnostic(TimerPreflightDiagnostic::AskCapacity)
}

#[test]
fn timer_sequence_overflow_restores_owned_state_diagnostic() -> proptest::test_runner::TestCaseResult
{
    timer_preflight_restoration_diagnostic(TimerPreflightDiagnostic::SequenceOverflow)
}

#[test]
fn timer_charged_bytes_overflow_restores_owned_state_diagnostic()
-> proptest::test_runner::TestCaseResult {
    timer_preflight_restoration_diagnostic(TimerPreflightDiagnostic::ChargedBytesOverflow)
}

#[test]
fn timer_preflight_rollback_collision_retains_both_errors_diagnostic()
-> proptest::test_runner::TestCaseResult {
    let run = RunId::new(86_042);
    let (mut shard, journal) = timer_due_regression_fixture(run)?;
    shard.seed_journal_sequence(run, vb_storage::EventSeq::new(u64::MAX))?;
    let state = shard
        .run_state_get(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("waiting run"))?
        .clone();
    let status = shard.runtime_state_get(run);
    let timers = shard.pending_timer_clone();
    let authorities = shard.pending_ask_authorities.clone();
    let sequence = shard.journal_seq_get(run);
    let counters = shard.counters().snapshot();
    let events = journal.snapshot()?;
    proptest::prop_assert!(!shard.checked_out_run_contains(run));
    let error = match shard.await_timer(run, state.clone(), PendingTimerKind::Wait) {
        Err(error) => error,
        Ok(_) => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "injected sequence exhaustion must fail",
            ));
        }
    };
    let RuntimeError::RollbackFailed {
        operation,
        primary,
        rollback,
    } = error
    else {
        return Err(proptest::test_runner::TestCaseError::fail(format!(
            "expected both preflight and rollback errors: {error:?}"
        )));
    };
    proptest::prop_assert_eq!(operation, "await timer preflight");
    proptest::prop_assert!(
        matches!(primary.as_ref(), RuntimeError::StorageJournalAppend { source }
        if matches!(source.as_ref(), vb_storage::JournalError::SequenceOverflow)),
        "assertion failed: {}",
        stringify!(
            matches!(primary.as_ref(), RuntimeError::StorageJournalAppend { source }
        if matches!(source.as_ref(), vb_storage::JournalError::SequenceOverflow))
        )
    );
    proptest::prop_assert!(matches!(rollback.as_ref(), RuntimeError::RunAlreadyExists));
    proptest::prop_assert_eq!(shard.run_state_get(run), Some(&state));
    proptest::prop_assert!(!shard.checked_out_run_contains(run));
    proptest::prop_assert_eq!(shard.runtime_state_get(run), status);
    proptest::prop_assert_eq!(shard.pending_timer_clone(), timers);
    proptest::prop_assert_eq!(&shard.pending_ask_authorities, &authorities);
    proptest::prop_assert_eq!(shard.journal_seq_get(run), sequence);
    proptest::prop_assert_eq!(shard.counters().snapshot(), counters);
    proptest::prop_assert_eq!(journal.snapshot()?, events);
    Ok(())
}
