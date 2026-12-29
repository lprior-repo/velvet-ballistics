use crate::shard::transitions::TransitionOutcome;

#[test]
fn empty_terminal_replays_tlc_commits() -> Result<(), Box<dyn std::error::Error>> {
    let rows = include_str!("../../tests/fixtures/empty_terminal.txt");
    check_assert_eq!(rows.lines().count(), 4);
    for row in rows.lines() {
        let fields: Vec<_> = row.split('|').collect();
        let [cause, io, appended, home] = fields.as_slice() else {
            return Err(row.into());
        };
        let capacity = NonZeroUsize::MIN.saturating_add(usize::from(*io == "accept"));
        let journal = Arc::new(VolatileRuntimeJournal::with_capacity(capacity));
        let mut shard = crate::shard::Shard::new_with_journal(runtime_config(), journal.clone())?;
        let run = RunId::new(37);
        let workflow = suspended_workflow().ok_or(row)?;
        shard.append_journal_event(RuntimeJournalEvent::RunSubmitted {
            run,
            workflow: workflow.digest(),
        })?;
        let state = crate::shard::helpers::make_run_state(workflow, run).ok_or(row)?;
        shard.checked_out_run_insert(run)?;
        let result = match *cause {
            "finish" => shard.finish_run(run, state.clone()),
            "fail" => shard.fail_run_state(run, state.clone()),
            _ => return Err(row.into()),
        };
        if *io == "full" {
            check_assert_eq!(
                result.err(),
                Some(RuntimeError::JournalFull { capacity: 1 }),
                "{row}"
            );
        } else {
            check_condition!(matches!(result?, TransitionOutcome::Applied));
        }
        let events = journal.snapshot()?;
        let [
            RuntimeJournalEvent::RunSubmitted { run: submitted, .. },
            tail @ ..,
        ] = events.as_slice()
        else {
            return Err(row.into());
        };
        check_assert_eq!(*submitted, run);
        let actual = match tail {
            [] => "none",
            [RuntimeJournalEvent::RunFinished { run: id, .. }] if *id == run => "finish",
            [RuntimeJournalEvent::RunFailed { run: id, .. }] if *id == run => "fail",
            _ => return Err(format!("{row}: {tail:?}").into()),
        };
        check_assert_eq!(actual, *appended);
        check_assert_eq!(shard.run_state_get(run), (*home == "map").then_some(&state));
        check_assert_eq!(shard.terminal_runs_contains(run), *home == "ended");
        check_condition!(!shard.checked_out_run_contains(run));
        let counters = shard.counters().snapshot();
        check_assert_eq!(counters.runs_completed, u64::from(*appended == "finish"));
        check_assert_eq!(counters.runs_failed, u64::from(*appended == "fail"));
    }
    Ok(())
}
