use crate::RuntimeError;
use crate::shard::types::{RunAggregate, RuntimeState};
use indexmap::IndexMap;
use proptest::{prop_assert, prop_assert_eq, test_runner::TestCaseResult};
use vb_core::ids::RunId;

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
