use super::*;

#[test]
fn terminal_membership_excludes_every_live_state_pair() {
    use RuntimeState::{Initial, Resumable, Resuming, Running};
    let states = [Initial, Running, Resumable, Resuming];
    for run in [RunId::new(0), RunId::new(u64::MAX)] {
        for before in states {
            for after in states {
                check_pair(run, before, after);
            }
        }
    }
}

fn check_pair(run: RunId, before: RuntimeState, after: RuntimeState) {
    let runs = IndexMap::new();
    let mut aggregate = RunAggregate::try_with_timer_capacity(1).unwrap();
    aggregate.checked_out_insert(run, 1).unwrap();
    assert_eq!(
        aggregate
            .runtime_state_insert(&runs, run, before, 1)
            .unwrap(),
        None
    );
    assert_eq!(aggregate.runtime_state_get(run), Some(before));
    assert!(aggregate.terminal_insert(&runs, run, 1).unwrap());
    assert!(aggregate.terminal_contains(run));
    assert!(!aggregate.checked_out_contains(run));
    assert_eq!(aggregate.runtime_state_get(run), None);
    assert!(matches!(
        aggregate.runtime_state_insert(&runs, run, after, 1),
        Err(crate::RuntimeError::RunAlreadyExists)
    ));
    assert_eq!(aggregate.runtime_state_get(run), None);
    assert!(aggregate.terminal_contains(run));
}
