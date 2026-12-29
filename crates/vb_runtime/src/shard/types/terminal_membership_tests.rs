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

fn seed_pair(target: RunId, peer: RunId, timer: PendingTimer) -> RunAggregate {
    let runs = IndexMap::new();
    let mut aggregate = RunAggregate::try_with_timer_capacity(2).unwrap();
    for (run, state) in [
        (target, RuntimeState::Running),
        (peer, RuntimeState::Resuming),
    ] {
        aggregate.checked_out_insert(run, 2).unwrap();
        assert_eq!(
            aggregate
                .runtime_state_insert(&runs, run, state, 2)
                .unwrap(),
            None
        );
        assert_eq!(
            aggregate
                .pending_action_insert(&runs, 2, run, ticket(run))
                .unwrap(),
            None
        );
        assert_eq!(
            aggregate
                .pending_timer_insert(&runs, 2, run, timer)
                .unwrap(),
            None
        );
    }
    assert!(aggregate.terminal_insert(&runs, target, 2).unwrap());
    assert!(!aggregate.terminal_insert(&runs, target, 2).unwrap());
    aggregate
}

fn pair() -> (RunAggregate, RunId, RunId, PendingTimer) {
    let timer = PendingTimer {
        step: StepIdx::new(2),
        kind: PendingTimerKind::Wait,
        generation: 4,
        deadline: Instant::now(),
    };
    let (target, peer) = (RunId::new(17), RunId::new(23));
    (seed_pair(target, peer, timer), target, peer, timer)
}

#[test]
fn terminal_rejects_pending_without_displacing_peer() {
    let (mut aggregate, target, peer, timer) = pair();
    let runs = IndexMap::new();
    assert!(matches!(
        aggregate.pending_action_insert(&runs, 2, target, ticket(target)),
        Err(crate::RuntimeError::RunNotFound)
    ));
    assert!(matches!(
        aggregate.pending_timer_insert(&runs, 2, target, timer),
        Err(crate::RuntimeError::RunNotFound)
    ));
    assert_eq!(aggregate.pending_action_get(target), None);
    assert_eq!(aggregate.pending_timer_get(target), None);
    assert_eq!(aggregate.pending_action_get(peer), Some(ticket(peer)));
    assert_eq!(aggregate.pending_timer_get(peer), Some(timer));
    assert_eq!(aggregate.pending_action_len(), 1);
    assert_eq!(aggregate.pending_timer_len(), 1);
}

#[test]
fn terminal_rejects_runtime_state_without_displacing_peer() {
    let (mut aggregate, target, peer, _) = pair();
    let runs = IndexMap::new();
    assert!(matches!(
        aggregate.runtime_state_insert(&runs, target, RuntimeState::Running, 2),
        Err(crate::RuntimeError::RunAlreadyExists)
    ));
    assert!(aggregate.terminal_contains(target));
    assert!(!aggregate.checked_out_contains(target));
    assert_eq!(aggregate.runtime_state_get(target), None);
    assert!(!aggregate.terminal_contains(peer));
    assert!(aggregate.checked_out_contains(peer));
    assert_eq!(
        aggregate.runtime_state_get(peer),
        Some(RuntimeState::Resuming)
    );
}
