#![forbid(unsafe_code)]

use super::operator_retry::{next_ticket, pending};
use super::support::{Case, RUN, TestResult};
use vb_core::action::{ActionFailureCode, ActionTicket};
use vb_runtime::RuntimeError;
use vb_storage::JournalEvent;
use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

fn schedules(rows: &[JournalEvent]) -> Vec<ActionTicket> {
    rows.iter()
        .filter_map(|row| match row {
            JournalEvent::ActionScheduledTicket { ticket, .. } => Some(*ticket),
            _ => None,
        })
        .collect()
}

#[test]
fn uncommitted_failure_cannot_authorize_the_retry_ticket() -> TestResult {
    let case = Case::new(Some((2, "0ms")), true)?;
    let first = {
        let (journal, runtime) = case.activate()?;
        let first = pending(&case, &runtime).ok_or("no first ticket")?;
        try_assert_eq!(schedules(&case.events(&journal)?), [first])?;
        first
    };
    try_assert_eq!(
        (first.run_attempt, first.attempt, first.capacity),
        (1, 1, 2)
    )?;
    // Refuse the failure batch itself, not a later write.
    let prefix = {
        let (journal, mut runtime) = case.open_write_limited(0)?;
        runtime.recover_and_resume(RUN)?;
        try_assert_eq!(next_ticket(&case, &mut runtime)?, first)?;
        let prefix = case.events(&journal)?;
        runtime.fail_action_from_ipc(first, ActionFailureCode::Timeout.into())?;
        try_assert_eq!(runtime.tick_all(), Err(RuntimeError::JournalPoisoned))?;
        try_assert_eq!(case.events(&journal)?, prefix)?;
        try_assert_eq!(pending(&case, &runtime), Some(first))?;
        prefix
    };
    let (journal, mut runtime) = case.open()?;
    try_assert_eq!(case.events(&journal)?, prefix)?;
    runtime.recover_and_resume(RUN)?;
    try_assert_eq!(next_ticket(&case, &mut runtime)?, first)?;
    let premature = ActionTicket {
        attempt: 2,
        ..first
    };
    try_assert_eq!(
        runtime.fail_action_from_ipc(premature, ActionFailureCode::Timeout.into()),
        Err(RuntimeError::InvalidActionCompletion)
    )?;
    try_assert_eq!(pending(&case, &runtime), Some(first))?;
    try_assert_eq!(case.events(&journal)?, prefix)?;
    runtime.fail_action_from_ipc(first, ActionFailureCode::Timeout.into())?;
    let second = next_ticket(&case, &mut runtime)?;
    ensure!(second.fencing_token > first.fencing_token)?;
    try_assert_eq!(
        second,
        ActionTicket {
            attempt: 2,
            fencing_token: second.fencing_token,
            ..first
        }
    )?;
    let committed = case.events(&journal)?;
    try_assert_eq!(schedules(&committed), [first, second])?;
    let suffix = committed
        .strip_prefix(prefix.as_slice())
        .ok_or("retry rewrote the durable prefix")?;
    let evidence: Vec<_> = suffix
        .iter()
        .filter_map(|row| match row {
            JournalEvent::ActionFailedEvent {
                run,
                step,
                action,
                attempt,
                ..
            } => Some((*run, *step, *action, *attempt)),
            _ => None,
        })
        .collect();
    try_assert_eq!(
        evidence,
        [(first.run, first.step, first.action, first.attempt)]
    )?;
    drop(runtime);
    drop(journal);
    let (journal, mut runtime) = case.open()?;
    runtime.recover_and_resume(RUN)?;
    try_assert_eq!(next_ticket(&case, &mut runtime)?, second)?;
    try_assert_eq!(
        runtime.fail_action_from_ipc(first, ActionFailureCode::Timeout.into()),
        Err(RuntimeError::StaleAttempt {
            incoming: 1,
            current: 2
        })
    )?;
    // The correct attempt with the previous fence is still not the issued ticket.
    try_assert_eq!(
        runtime.fail_action_from_ipc(premature, ActionFailureCode::Timeout.into()),
        Err(RuntimeError::StaleFencingToken {
            incoming: first.fencing_token
        })
    )?;
    try_assert_eq!(pending(&case, &runtime), Some(second))?;
    try_assert_eq!(case.events(&journal)?, committed)?;
    Ok(())
}
