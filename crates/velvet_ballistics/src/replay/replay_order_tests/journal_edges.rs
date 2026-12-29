//! ReplayOrder.Extend at the first repeat control: the back edge, same-step
//! re-entry, exit, and four invalid jumps. Each fork has its own admitted run.
use super::*;
use std::collections::BTreeSet;

pub(super) fn check_control_extensions(plan: &CompiledWorkflow, fixture: &str) -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = open(dir.path())?;
    let mut seen = BTreeSet::new();
    for row in fixture.lines().filter(|row| row.starts_with("01234")) {
        let (steps, accepted) = parse_row(row)?;
        let [0, 1, 2, 3, 4, next] = steps.as_slice() else {
            continue;
        };
        check_condition!(seen.insert(*next), "duplicate control edge: {row}");
        let run = RunId::new(u64::from(*next).checked_add(1).ok_or("run id overflow")?);
        seeded_run(&journal, plan, &[], run)?;
        append_steps(&journal, run, &steps)?;
        check_recovery(&journal, run, &steps, *next, accepted)?;
    }
    check_assert_eq!(seen, (0..=6).collect::<BTreeSet<u16>>());
    Ok(())
}

fn check_recovery(
    journal: &FjallJournal,
    run: RunId,
    steps: &[u16],
    next: u16,
    accepted: bool,
) -> TestResult {
    let result = recover_run_for_plan(journal, run, &mut ActionReplayTracker::new());
    if !accepted {
        return check_rejection(next, result);
    }
    let recovered: Vec<_> = result?
        .into_iter()
        .filter_map(|event| match event {
            JournalEvent::StepStarted { step, .. } => Some(step.get()),
            _ => None,
        })
        .collect();
    check_assert_eq!(recovered, steps);
    Ok(())
}

fn check_rejection(next: u16, result: Result<Vec<JournalEvent>, RecoveryError>) -> TestResult {
    let Err(RecoveryError::ReplayDivergence { step, detail }) = result else {
        return Err(format!("expected divergence at 4 -> {next}, got {result:?}").into());
    };
    let expected = if next < 4 {
        format!("step {next} executed before previous step 4")
    } else {
        format!("step {next} is not a control successor of step 4")
    };
    check_assert_eq!(step.get(), next);
    check_assert_eq!(detail, expected);
    Ok(())
}
