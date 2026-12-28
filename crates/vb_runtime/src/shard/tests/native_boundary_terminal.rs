use super::action_ticket;
use crate::RuntimeError;
use crate::shard::types::{PendingTimer, PendingTimerKind, RunAggregate, RuntimeState};
use indexmap::IndexMap;
use proptest::{prop_assert, prop_assert_eq, test_runner::TestCaseResult};
use vb_core::ids::{RunId, StepIdx};

#[test]
fn terminal_membership_precedes_missing_checkout_but_not_failed_state() -> TestCaseResult {
    use RuntimeState::{Failed, Initial, Resumable, Resuming, Running};
    let live = [Initial, Running, Resumable, Resuming];
    let runs = IndexMap::new();
    let run = RunId::new(1);
    for before in live {
        let mut aggregate = RunAggregate::try_with_timer_capacity(1)?;
        aggregate.checked_out_insert(run, 1)?;
        prop_assert_eq!(aggregate.runtime_state_insert(&runs, run, before, 1)?, None);
        prop_assert_eq!(aggregate.runtime_state_get(run), Some(before));
        prop_assert!(aggregate.run_is_live_for_boundary(&runs, run));
        prop_assert!(aggregate.terminal_insert(&runs, run, 1)?);
        let check = |a: &RunAggregate| -> TestCaseResult {
            prop_assert!(a.terminal_contains(run));
            prop_assert!(!a.checked_out_contains(run));
            prop_assert!(!a.run_is_live_for_boundary(&runs, run));
            prop_assert_eq!(a.runtime_state_get(run), None);
            Ok(())
        };
        check(&aggregate)?;
        prop_assert!(!aggregate.terminal_insert(&runs, run, 1)?);
        check(&aggregate)?;
        for after in live {
            prop_assert_eq!(
                aggregate.runtime_state_insert(&runs, run, after, 1),
                Err(RuntimeError::RunAlreadyExists)
            );
            check(&aggregate)?;
        }
        prop_assert_eq!(
            aggregate.runtime_state_insert(&runs, run, Failed, 1),
            Err(RuntimeError::UnsupportedOperation {
                operation: "runtime_state_failed_terminal_split"
            })
        );
        check(&aggregate)?;
    }
    Ok(())
}

#[test]
fn terminal_cleanup_and_pending_refusals_leave_other_run_live() -> TestCaseResult {
    let runs = IndexMap::new();
    let mut aggregate = RunAggregate::try_with_timer_capacity(2)?;
    let run = RunId::new(1);
    let other = RunId::new(2);
    let deadline = std::time::Instant::now();
    let timer = |generation| PendingTimer {
        step: StepIdx::new(3),
        kind: PendingTimerKind::Wait,
        generation,
        deadline,
    };
    let ticket = |id| action_ticket(id, StepIdx::new(4));
    for (id, generation) in [(run, 1), (other, 2)] {
        aggregate.checked_out_insert(id, 2)?;
        prop_assert_eq!(
            aggregate.runtime_state_insert(&runs, id, RuntimeState::Running, 2)?,
            None
        );
        prop_assert_eq!(
            aggregate.pending_timer_insert(&runs, 2, id, timer(generation))?,
            None
        );
        prop_assert_eq!(
            aggregate.pending_action_insert(&runs, 2, id, ticket(id))?,
            None
        );
        prop_assert_eq!(aggregate.pending_timer_get(id), Some(timer(generation)));
        prop_assert_eq!(aggregate.pending_action_get(id), Some(ticket(id)));
    }
    prop_assert!(aggregate.terminal_insert(&runs, run, 2)?);
    let check = |a: &RunAggregate| -> TestCaseResult {
        prop_assert!(a.terminal_contains(run));
        prop_assert!(!a.checked_out_contains(run));
        prop_assert_eq!(a.runtime_state_get(run), None);
        prop_assert_eq!(a.pending_action_get(run), None);
        prop_assert_eq!(a.pending_timer_get(run), None);
        prop_assert_eq!(a.pending_action_len(), 1);
        prop_assert_eq!(a.pending_timer_len(), 1);
        prop_assert!(a.checked_out_contains(other));
        prop_assert!(a.run_is_live_for_boundary(&runs, other));
        prop_assert_eq!(a.runtime_state_get(other), Some(RuntimeState::Running));
        prop_assert_eq!(a.pending_action_get(other), Some(ticket(other)));
        prop_assert_eq!(a.pending_timer_get(other), Some(timer(2)));
        Ok(())
    };
    check(&aggregate)?;
    // A single slot is still occupied: liveness must win over capacity.
    prop_assert_eq!(
        aggregate.pending_action_insert(&runs, 1, run, ticket(run)),
        Err(RuntimeError::RunNotFound)
    );
    check(&aggregate)?;
    prop_assert_eq!(
        aggregate.pending_timer_insert(&runs, 1, run, timer(3)),
        Err(RuntimeError::RunNotFound)
    );
    check(&aggregate)
}
