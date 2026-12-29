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

#[test]
fn terminal_restore_preserves_order_and_clamps_stale_positions() {
    let runs = IndexMap::new();
    let [oldest, newest] = [RunId::new(1), RunId::new(2)];
    for (requested, expected) in [(0, 0), (1, 1), (usize::MAX, 1)] {
        let mut aggregate = RunAggregate::try_with_timer_capacity(2).unwrap();
        for run in [oldest, newest] {
            aggregate.checked_out_insert(run, 2).unwrap();
            assert!(aggregate.terminal_insert(&runs, run, 2).unwrap());
        }
        assert_eq!(aggregate.terminal_position(oldest), Some(0));
        assert_eq!(aggregate.terminal_position(newest), Some(1));
        aggregate.terminal_remove(oldest);
        assert_eq!(aggregate.terminal_position(oldest), None);
        assert_eq!(aggregate.terminal_position(newest), Some(0));
        aggregate.restore_terminal_position(oldest, requested);
        assert_eq!(aggregate.terminal_position(oldest), Some(expected));
        assert_eq!(aggregate.terminal_position(newest), Some(1 - expected));
    }
}
