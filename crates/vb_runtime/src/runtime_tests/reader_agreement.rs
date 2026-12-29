// Every reader that sees one row at a time says what the function said that it replaced:
// on every cut of every history, behind every damage and on histories thrown together.

mod old {
    include!("old_readers.rs");
}

use crate::recovery::readers::{AdmissionRows, RunEnding, read};

/// Histories thrown together from the rows of each case, and their longest length.
const THROWN: usize = 1_500;
const LONGEST: u64 = 40;

struct Reading<'a> {
    facts: crate::runtime::RunFacts<'a>,
    plan: &'a CompiledWorkflow,
}

impl Reading<'_> {
    fn agrees(&self, rows: &[J]) -> Check {
        let read_rows = crate::runtime::RunRows::read(rows, &self.facts);
        let steps = self.plan.node_count();
        check_assert_eq!(
            read_rows.action_attempts.of(steps),
            old::action_attempts(rows, steps)
        );
        check_assert_eq!(read_rows.tenant.tenant(), old::tenant(rows));
        check_assert_eq!(read_rows.bytes.total()?, old::journal_bytes(rows)?);
        check_assert_eq!(read_rows.token.token(), old::highest_token(rows));
        check_assert_eq!(read_rows.issued.count(), old::issued(rows));
        let ending = read(RunEnding::default(), rows);
        check_assert_eq!(ending.attempt(), old::current_run_attempt(rows));
        check_assert_eq!(ending.is_over(), old::is_over(rows));
        let admissions = read(AdmissionRows::default(), rows);
        check_assert_eq!(admissions.current(), old::sole_admission(rows));
        check_assert_eq!(
            read_rows.charge.started_handler(self.plan),
            old::is_routed_handler_start(rows, self.plan)
        );
        check_assert_eq!(
            read_rows.immediate.validate(self.plan),
            old::immediate_retry(rows, self.plan)
        );
        if !ending.is_over() {
            let behind = old::latest_retry_timer(rows).map(|(_, behind)| behind.min(4));
            check_assert_eq!(read_rows.timer.rows_behind(), behind);
        }
        self.schedules_agree(&read_rows, rows);
        Ok(())
    }

    fn schedules_agree(&self, read_rows: &crate::runtime::RunRows, rows: &[J]) {
        let suspended = &read_rows.suspended;
        for step in (0..self.plan.node_count()).map(StepIdx::new) {
            let wait = suspended.wait(step);
            let ask = suspended.ask(step);
            assert_eq!(wait, old::open_schedule(rows, RUN, step, false));
            assert_eq!(ask, old::open_schedule(rows, RUN, step, true));
            for (at, _) in wait.into_iter().chain(ask) {
                let deadline = old::deadline(rows, RUN, step, at);
                assert_eq!(suspended.deadline(step, at), deadline);
            }
        }
    }
}

/// Rows of the history in any order, numbered as a journal numbers them.
fn thrown(rows: &[J], seed: &mut u64) -> Vec<J> {
    let mut next = |below: u64| {
        *seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (*seed >> 33) % below
    };
    let length = 1 + next(LONGEST);
    let picked = (0..length).map(|number| {
        let row = &rows[usize::try_from(next(rows.len() as u64)).unwrap_or(0)];
        numbered(row, number)
    });
    picked.collect()
}

fn readers_agree(case: Case) -> Check {
    install_deterministic_time_source_for_test(DeterministicTimeSource::new(1_000));
    let (world, plan) = history(case)?;
    let rows = world.db.events_for_run_full(RUN)?;
    let prefix = Runtime::recovery_prefix_evidence(rows.clone())?;
    let recovered = world.runtime.load_recovery_artifact_and_workflow(
        world.db.clone(),
        prefix.admission.artifact_digest(),
        RuntimePolicy::Strict,
    )?;
    let action_abis = crate::runtime::action_abis(&recovered)?;
    let origin = crate::recovery::recover_run_budget_origin(&rows, RUN, &prefix.admission)?;
    let reading = Reading {
        facts: prefix.facts(RUN, &recovered, origin, &action_abis),
        plan: &plan,
    };
    for cut in 0..=rows.len() {
        reading.agrees(&rows[..cut])?;
    }
    for at in 0..rows.len() {
        for (_, rows) in damaged(&rows, at, 6) {
            reading.agrees(&renumbered(&rows))?;
            reading.agrees(&renumbered(&rows)[..rows.len().min(at + 3)])?;
        }
    }
    let mut seed = 0x5eed;
    for _ in 0..THROWN {
        reading.agrees(&thrown(&rows, &mut seed))?;
    }
    Ok(())
}

#[test]
fn each_reader_agrees_with_the_function_that_it_replaced() -> Check {
    std::thread::scope(|scope| {
        let cases = CASES.map(|case| {
            let agree = move || readers_agree(case).map_err(|error| error.to_string());
            (case.name, scope.spawn(agree))
        });
        for (name, case) in cases {
            let agreed = case.join().map_err(|_| format!("{name}: see above"))?;
            agreed.map_err(|error| format!("{name}: {error}"))?;
        }
        Ok(())
    })
}
