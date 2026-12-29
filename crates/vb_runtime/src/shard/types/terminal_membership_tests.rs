use super::*;
use crate::test_assertions::TestResult;

#[test]
fn terminal_membership_excludes_every_live_state_pair() -> TestResult {
    use RuntimeState::{Initial, Resumable, Resuming, Running};
    let states = [Initial, Running, Resumable, Resuming];
    for run in [RunId::new(0), RunId::new(u64::MAX)] {
        for before in states {
            for after in states {
                check_pair(run, before, after)?;
            }
        }
    }
    Ok(())
}

fn check_pair(run: RunId, before: RuntimeState, after: RuntimeState) -> TestResult {
    let runs = IndexMap::new();
    let mut aggregate = RunAggregate::try_with_timer_capacity(1)?;
    aggregate.checked_out_insert(run, 1)?;
    check_assert_eq!(aggregate.runtime_state_insert(&runs, run, before, 1)?, None);
    check_assert_eq!(aggregate.runtime_state_get(run), Some(before));
    check_condition!(aggregate.terminal_insert(&runs, run, 1)?);
    check_condition!(aggregate.terminal_contains(run));
    check_condition!(!aggregate.checked_out_contains(run));
    check_assert_eq!(aggregate.runtime_state_get(run), None);
    check_condition!(matches!(
        aggregate.runtime_state_insert(&runs, run, after, 1),
        Err(crate::RuntimeError::RunAlreadyExists)
    ));
    check_assert_eq!(aggregate.runtime_state_get(run), None);
    check_condition!(aggregate.terminal_contains(run));
    Ok(())
}

#[test]
fn terminal_restore_preserves_order_and_clamps_stale_positions() -> TestResult {
    let runs = IndexMap::new();
    let [oldest, newest] = [RunId::new(1), RunId::new(2)];
    for (requested, expected) in [(0, 0), (1, 1), (usize::MAX, 1)] {
        let mut aggregate = RunAggregate::try_with_timer_capacity(2)?;
        for run in [oldest, newest] {
            aggregate.checked_out_insert(run, 2)?;
            check_condition!(aggregate.terminal_insert(&runs, run, 2)?);
        }
        check_assert_eq!(aggregate.terminal_position(oldest), Some(0));
        check_assert_eq!(aggregate.terminal_position(newest), Some(1));
        aggregate.terminal_remove(oldest);
        check_assert_eq!(aggregate.terminal_position(oldest), None);
        check_assert_eq!(aggregate.terminal_position(newest), Some(0));
        aggregate.restore_terminal_position(oldest, requested);
        check_assert_eq!(aggregate.terminal_position(oldest), Some(expected));
        check_assert_eq!(aggregate.terminal_position(newest), Some(1 - expected));
    }
    Ok(())
}

fn ticket(run: RunId) -> ActionTicket {
    ActionTicket {
        run,
        step: StepIdx::new(1),
        seq: vb_core::ids::SeqNo::new(2),
        action: ActionId::new(3),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: 7,
        capacity: 2,
        fencing_token: 9,
    }
}

fn seed_pair(target: RunId, peer: RunId, timer: PendingTimer) -> TestResult<RunAggregate> {
    let runs = IndexMap::new();
    let mut aggregate = RunAggregate::try_with_timer_capacity(2)?;
    for (run, state) in [
        (target, RuntimeState::Running),
        (peer, RuntimeState::Resuming),
    ] {
        aggregate.checked_out_insert(run, 2)?;
        check_assert_eq!(aggregate.runtime_state_insert(&runs, run, state, 2)?, None);
        check_assert_eq!(
            aggregate.pending_action_insert(&runs, 2, run, ticket(run))?,
            None
        );
        check_assert_eq!(aggregate.pending_timer_insert(&runs, 2, run, timer)?, None);
    }
    check_condition!(aggregate.terminal_insert(&runs, target, 2)?);
    check_condition!(!aggregate.terminal_insert(&runs, target, 2)?);
    Ok(aggregate)
}

fn pair() -> TestResult<(RunAggregate, RunId, RunId, PendingTimer)> {
    let timer = PendingTimer {
        step: StepIdx::new(2),
        kind: PendingTimerKind::Wait,
        generation: 4,
        deadline: Instant::now(),
    };
    let (target, peer) = (RunId::new(17), RunId::new(23));
    Ok((seed_pair(target, peer, timer)?, target, peer, timer))
}

#[test]
fn terminal_rejects_pending_without_displacing_peer() -> TestResult {
    let (mut aggregate, target, peer, timer) = pair()?;
    let runs = IndexMap::new();
    check_condition!(matches!(
        aggregate.pending_action_insert(&runs, 2, target, ticket(target)),
        Err(crate::RuntimeError::RunNotFound)
    ));
    check_condition!(matches!(
        aggregate.pending_timer_insert(&runs, 2, target, timer),
        Err(crate::RuntimeError::RunNotFound)
    ));
    check_assert_eq!(aggregate.pending_action_get(target), None);
    check_assert_eq!(aggregate.pending_timer_get(target), None);
    check_assert_eq!(aggregate.pending_action_get(peer), Some(ticket(peer)));
    check_assert_eq!(aggregate.pending_timer_get(peer), Some(timer));
    check_assert_eq!(aggregate.pending_action_len(), 1);
    check_assert_eq!(aggregate.pending_timer_len(), 1);
    Ok(())
}

#[test]
fn terminal_rejects_runtime_state_without_displacing_peer() -> TestResult {
    let (mut aggregate, target, peer, _) = pair()?;
    let runs = IndexMap::new();
    check_condition!(matches!(
        aggregate.runtime_state_insert(&runs, target, RuntimeState::Running, 2),
        Err(crate::RuntimeError::RunAlreadyExists)
    ));
    check_condition!(aggregate.terminal_contains(target));
    check_condition!(!aggregate.checked_out_contains(target));
    check_assert_eq!(aggregate.runtime_state_get(target), None);
    check_condition!(!aggregate.terminal_contains(peer));
    check_condition!(aggregate.checked_out_contains(peer));
    check_assert_eq!(
        aggregate.runtime_state_get(peer),
        Some(RuntimeState::Resuming)
    );
    Ok(())
}
