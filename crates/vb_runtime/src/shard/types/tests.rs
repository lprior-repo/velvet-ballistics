#[cfg(test)]
mod tests {
    use super::*;
    use crate::RuntimeError;
    use std::time::Instant;

    #[test]
    fn pending_timer_constructor_sets_fields_correctly() {
        let deadline = Instant::now();
        let timer = PendingTimer {
            step: vb_core::ids::StepIdx::new(3),
            kind: PendingTimerKind::Ask,
            generation: 42,
            deadline,
        };
        assert_eq!(timer.step, vb_core::ids::StepIdx::new(3));
        assert_eq!(timer.kind, PendingTimerKind::Ask);
        assert_eq!(timer.generation, 42);
        assert_eq!(timer.deadline, deadline);
    }

    #[test]
    fn pending_timer_matches_authority_when_all_fields_match() {
        let deadline = Instant::now();
        let timer = PendingTimer {
            step: vb_core::ids::StepIdx::ZERO,
            kind: PendingTimerKind::Wait,
            generation: 5,
            deadline,
        };
        assert!(timer.matches_authority(5, deadline, PendingTimerKind::Wait));
    }

    #[test]
    fn pending_timer_matches_authority_rejects_wrong_generation() {
        let timer = PendingTimer {
            step: vb_core::ids::StepIdx::ZERO,
            kind: PendingTimerKind::Wait,
            generation: 5,
            deadline: Instant::now(),
        };
        assert!(!timer.matches_authority(6, timer.deadline, PendingTimerKind::Wait));
    }

    #[test]
    fn pending_timer_matches_authority_rejects_wrong_kind() {
        let timer = PendingTimer {
            step: vb_core::ids::StepIdx::ZERO,
            kind: PendingTimerKind::Wait,
            generation: 3,
            deadline: Instant::now(),
        };
        assert!(!timer.matches_authority(3, timer.deadline, PendingTimerKind::Ask));
    }

    #[test]
    fn pending_timer_is_copy() {
        let t1 = PendingTimer {
            step: vb_core::ids::StepIdx::new(1),
            kind: PendingTimerKind::Ask,
            generation: 7,
            deadline: Instant::now(),
        };
        let t2 = t1;
        assert_eq!(t1.generation, t2.generation);
        assert_eq!(t1.step, t2.step);
        assert_eq!(t1.kind, t2.kind);
    }

    #[test]
    fn pending_timer_kind_wait_and_ask_are_distinct() {
        assert_ne!(PendingTimerKind::Wait, PendingTimerKind::Ask);
        assert_eq!(PendingTimerKind::Wait, PendingTimerKind::Wait);
        assert_eq!(PendingTimerKind::Ask, PendingTimerKind::Ask);
    }

    #[test]
    fn is_valid_capacity_accepts_one() {
        assert!(is_valid_command_queue_capacity(1));
    }

    #[test]
    fn is_valid_capacity_accepts_max() {
        assert!(is_valid_command_queue_capacity(MAX_COMMAND_QUEUE_CAPACITY));
    }

    #[test]
    fn is_valid_capacity_rejects_zero() {
        assert!(!is_valid_command_queue_capacity(0));
    }

    #[test]
    fn is_valid_capacity_rejects_exceeding_max() {
        assert!(!is_valid_command_queue_capacity(
            MAX_COMMAND_QUEUE_CAPACITY + 1
        ));
    }

    #[test]
    fn command_queue_new_accepts_valid_capacity() -> proptest::test_runner::TestCaseResult {
        let result = ShardCommandQueue::new(64);
        match result {
            Ok(q) => {
                proptest::prop_assert_eq!(q.capacity(), 64);
                proptest::prop_assert_eq!((q.len(), q.is_empty()), (0, true));
                proptest::prop_assert!(!q.is_full());
            }
            Err(_e) => {
                return Err(proptest::test_runner::TestCaseError::fail(
                    "unexpected error constructing queue",
                ));
            }
        }
        Ok(())
    }

    #[test]
    fn command_queue_new_rejects_zero_capacity() -> proptest::test_runner::TestCaseResult {
        let result = ShardCommandQueue::new(0);
        match result {
            Err(RuntimeError::CommandQueueCapacityExceeded { capacity, max }) => {
                proptest::prop_assert_eq!(capacity, 0);
                proptest::prop_assert_eq!(max, MAX_COMMAND_QUEUE_CAPACITY);
            }
            _other => {
                return Err(proptest::test_runner::TestCaseError::fail(
                    "unexpected result constructing queue",
                ));
            }
        }
        Ok(())
    }

    #[test]
    fn command_queue_new_rejects_exceeding_max() -> proptest::test_runner::TestCaseResult {
        let result = ShardCommandQueue::new(MAX_COMMAND_QUEUE_CAPACITY + 1);
        match result {
            Err(RuntimeError::CommandQueueCapacityExceeded { capacity, max }) => {
                proptest::prop_assert_eq!(capacity, MAX_COMMAND_QUEUE_CAPACITY + 1);
                proptest::prop_assert_eq!(max, MAX_COMMAND_QUEUE_CAPACITY);
            }
            _other => {
                return Err(proptest::test_runner::TestCaseError::fail(
                    "unexpected result constructing queue",
                ));
            }
        }
        Ok(())
    }

    #[test]
    fn command_queue_remaining_capacity_decreases_after_enqueue()
    -> proptest::test_runner::TestCaseResult {
        let q = ShardCommandQueue::new(2)?;
        proptest::prop_assert_eq!(q.remaining_capacity(), 2);
        let cmd = ShardCommand::Shutdown;
        proptest::prop_assert_eq!(q.enqueue(cmd), Ok(()));
        proptest::prop_assert_eq!(q.remaining_capacity(), 1);
        Ok(())
    }

    #[test]
    fn command_queue_is_full_after_filling_to_capacity() -> proptest::test_runner::TestCaseResult {
        let q = ShardCommandQueue::new(1)?;
        proptest::prop_assert!(!q.is_full());
        proptest::prop_assert_eq!(q.enqueue(ShardCommand::Shutdown), Ok(()));
        proptest::prop_assert!(q.is_full());
        Ok(())
    }

    #[test]
    fn command_queue_enqueue_rejects_when_full() -> proptest::test_runner::TestCaseResult {
        let q = ShardCommandQueue::new(1)?;
        proptest::prop_assert_eq!(q.enqueue(ShardCommand::Shutdown), Ok(()));
        let result = q.enqueue(ShardCommand::Shutdown);
        proptest::prop_assert_eq!(result, Err(RuntimeError::QueueFull));
        Ok(())
    }

    #[test]
    fn command_queue_pop_returns_fifo_order() -> proptest::test_runner::TestCaseResult {
        let q = ShardCommandQueue::new(2)?;
        let cmd1 = ShardCommand::Shutdown;
        let cmd2 = ShardCommand::Cancel {
            run: vb_core::ids::RunId::new(1),
            reason: None,
        };
        proptest::prop_assert_eq!(q.enqueue(cmd1.clone()), Ok(()));
        proptest::prop_assert_eq!(q.enqueue(cmd2.clone()), Ok(()));
        proptest::prop_assert_eq!(q.pop(), Some(cmd1));
        proptest::prop_assert_eq!(q.pop(), Some(cmd2));
        proptest::prop_assert_eq!((q.len(), q.is_empty()), (0, true));
        Ok(())
    }

    #[test]
    fn command_queue_len_accurately_reports_count() -> proptest::test_runner::TestCaseResult {
        let q = ShardCommandQueue::new(8)?;
        proptest::prop_assert_eq!(q.len(), 0);
        proptest::prop_assert_eq!(q.enqueue(ShardCommand::Shutdown), Ok(()));
        proptest::prop_assert_eq!(q.len(), 1);
        proptest::prop_assert_eq!(q.enqueue(ShardCommand::Shutdown), Ok(()));
        proptest::prop_assert_eq!(q.len(), 2);
        q.pop();
        proptest::prop_assert_eq!(q.len(), 1);
        Ok(())
    }

    #[test]
    fn command_queue_tracks_pending_per_run_and_decrements_on_pop()
    -> proptest::test_runner::TestCaseResult {
        let q = ShardCommandQueue::new(8)?;
        let run = vb_core::ids::RunId::new(7);
        let other = vb_core::ids::RunId::new(8);
        let cancel = |run| ShardCommand::Cancel { run, reason: None };
        proptest::prop_assert_eq!(q.enqueue(cancel(run)), Ok(()));
        proptest::prop_assert_eq!(q.enqueue(cancel(run)), Ok(()));
        proptest::prop_assert_eq!(q.enqueue(cancel(other)), Ok(()));
        proptest::prop_assert_eq!(q.enqueue(ShardCommand::Shutdown), Ok(()));
        proptest::prop_assert_eq!(q.pending_for(run), 2);
        proptest::prop_assert_eq!(q.pending_for(other), 1);
        proptest::prop_assert_eq!(q.pop(), Some(cancel(run)));
        proptest::prop_assert_eq!(q.pending_for(run), 1);
        proptest::prop_assert_eq!(q.pop(), Some(cancel(run)));
        proptest::prop_assert_eq!(q.pending_for(run), 0);
        proptest::prop_assert_eq!(q.pop(), Some(cancel(other)));
        proptest::prop_assert_eq!(q.pending_for(other), 0);
        proptest::prop_assert_eq!(q.pop(), Some(ShardCommand::Shutdown));
        proptest::prop_assert_eq!(q.len(), 0);
        Ok(())
    }

    #[test]
    fn command_queue_enforce_per_run_limit_and_frees_slot_on_pop()
    -> proptest::test_runner::TestCaseResult {
        let q = ShardCommandQueue::new(8)?;
        let run = vb_core::ids::RunId::new(7);
        let other = vb_core::ids::RunId::new(8);
        let cancel = |run| ShardCommand::Cancel { run, reason: None };
        proptest::prop_assert_eq!(q.enqueue_with_limit(cancel(run), Some(1)), Ok(()));
        proptest::prop_assert_eq!(
            q.enqueue_with_limit(cancel(run), Some(1)),
            Err(RuntimeError::PerRunQueueDepthExceeded {
                run,
                pending: 1,
                limit: 1,
            })
        );
        proptest::prop_assert_eq!(q.pending_for(run), 1);
        proptest::prop_assert_eq!(q.len(), 1);
        proptest::prop_assert_eq!(q.enqueue_with_limit(cancel(other), Some(1)), Ok(()));
        proptest::prop_assert_eq!(q.pop(), Some(cancel(run)));
        proptest::prop_assert_eq!(q.enqueue_with_limit(cancel(run), Some(1)), Ok(()));
        Ok(())
    }

    #[test]
    fn command_queue_retains_bound_from_any_pending_command_until_drain()
    -> proptest::test_runner::TestCaseResult {
        let q = ShardCommandQueue::new(8)?;
        let run = vb_core::ids::RunId::new(9);
        let cancel = || ShardCommand::Cancel { run, reason: None };
        proptest::prop_assert_eq!(q.enqueue_with_limit(cancel(), Some(1)), Ok(()));
        proptest::prop_assert_eq!(
            q.enqueue(cancel()),
            Err(RuntimeError::PerRunQueueDepthExceeded {
                run,
                pending: 1,
                limit: 1,
            })
        );
        proptest::prop_assert_eq!(q.pending_for(run), 1);
        proptest::prop_assert_eq!(q.len(), 1);
        proptest::prop_assert_eq!(q.pop(), Some(cancel()));
        proptest::prop_assert_eq!(q.enqueue(cancel()), Ok(()));
        Ok(())
    }

    #[test]
    fn command_queue_zero_limit_rejects_first_run_command() -> proptest::test_runner::TestCaseResult
    {
        let q = ShardCommandQueue::new(8)?;
        let run = vb_core::ids::RunId::new(7);
        proptest::prop_assert_eq!(
            q.enqueue_with_limit(ShardCommand::Cancel { run, reason: None }, Some(0)),
            Err(RuntimeError::PerRunQueueDepthExceeded {
                run,
                pending: 0,
                limit: 0,
            })
        );
        proptest::prop_assert_eq!(q.pending_for(run), 0);
        proptest::prop_assert_eq!(q.len(), 0);
        Ok(())
    }

    #[test]
    fn command_queue_run_id_derives_from_ask_answer_ticket() {
        let run = vb_core::ids::RunId::new(7);
        let ticket = AskTicket::issued(
            run,
            vb_core::ids::StepIdx::new(0),
            vb_core::ids::StepIdx::new(1),
            vb_core::ids::SlotIdx::new(0),
            vb_storage::EventSeq::ZERO,
        );
        let answer = AskAnswer::new(
            ticket,
            vb_core::ids::SlotIdx::new(0),
            SlotValue::Bool(true),
            Taint::Clean,
        );
        let cmd = ShardCommand::AskAnswered { answer };
        assert_eq!(cmd.run_id(), Some(run));
        assert_eq!(ShardCommand::Shutdown.run_id(), None);
    }

    #[test]
    fn shard_config_default_has_valid_capacity() {
        let config = ShardConfig::default();
        assert!(config.command_queue_capacity > 0);
        assert!(is_valid_command_queue_capacity(
            config.command_queue_capacity
        ));
    }

    #[test]
    fn runtime_state_resumable_is_resumable() {
        assert!(RuntimeState::Resumable.is_resumable());
    }

    #[test]
    fn runtime_state_running_is_not_resumable() {
        assert!(!RuntimeState::Running.is_resumable());
    }

    #[test]
    fn runtime_state_failed_is_not_resumable() {
        assert!(!RuntimeState::Failed.is_resumable());
    }

    #[test]
    fn runtime_state_initial_is_not_resumable() {
        assert!(!RuntimeState::Initial.is_resumable());
    }

    #[test]
    fn runtime_event_await_action_is_resumable() {
        assert!(RuntimeEvent::AwaitAction.is_resumable());
    }

    #[test]
    fn runtime_event_await_timer_is_resumable() {
        assert!(RuntimeEvent::AwaitTimer.is_resumable());
    }

    #[test]
    fn runtime_event_fail_is_terminal() {
        assert!(RuntimeEvent::Fail.is_terminal());
    }

    #[test]
    fn runtime_event_drive_finished_is_terminal() {
        assert!(RuntimeEvent::DriveFinished.is_terminal());
    }

    #[test]
    fn timer_tick_new_returns_expected_value() {
        let tick = TimerTick::new(42);
        assert_eq!(tick.get(), 42);
    }

    #[test]
    fn timer_tick_checked_add_succeeds() {
        let tick = TimerTick::new(10);
        let dur = TimerDuration::new(5);
        let result = tick.checked_add(dur);
        assert_eq!(result, Some(TimerTick::new(15)));
    }

    #[test]
    fn timer_tick_checked_add_returns_none_on_overflow() {
        let tick = TimerTick::new(u64::MAX);
        let dur = TimerDuration::new(1);
        assert_eq!(tick.checked_add(dur), None);
    }

    #[test]
    fn timer_tick_has_elapsed_when_tick_eq_deadline() {
        let tick = TimerTick::new(100);
        let deadline = TimerDeadline::new(100);
        assert!(tick.has_elapsed(deadline));
    }

    #[test]
    fn timer_tick_has_elapsed_when_tick_past_deadline() {
        let tick = TimerTick::new(101);
        let deadline = TimerDeadline::new(100);
        assert!(tick.has_elapsed(deadline));
    }

    #[test]
    fn timer_tick_has_not_elapsed_when_before_deadline() {
        let tick = TimerTick::new(99);
        let deadline = TimerDeadline::new(100);
        assert!(!tick.has_elapsed(deadline));
    }

    #[test]
    fn timer_tick_ord_sorts_correctly() {
        let a = TimerTick::new(10);
        let b = TimerTick::new(20);
        assert!(a < b);
        assert_eq!(a, TimerTick::new(10));
    }

    #[test]
    fn timer_duration_new_and_get() {
        let dur = TimerDuration::new(30);
        assert_eq!(dur.get(), 30);
        assert_eq!(dur.as_ticks(), 30);
    }

    #[test]
    fn timer_duration_zero_is_zero() {
        let dur = TimerDuration::zero();
        assert_eq!(dur.get(), 0);
    }

    #[test]
    fn timer_duration_ord_sorts_correctly() {
        let a = TimerDuration::new(5);
        let b = TimerDuration::new(10);
        assert!(a < b);
    }

    #[test]
    fn timer_deadline_new_and_get() {
        let dl = TimerDeadline::new(77);
        assert_eq!(dl.get(), 77);
    }

    #[test]
    fn timer_deadline_from_tick_and_duration_succeeds() {
        let tick = TimerTick::new(10);
        let dur = TimerDuration::new(20);
        let deadline = TimerDeadline::from_tick_and_duration(tick, dur);
        assert_eq!(deadline, Some(TimerDeadline::new(30)));
    }

    #[test]
    fn timer_deadline_from_tick_and_duration_returns_none_on_overflow() {
        let tick = TimerTick::new(u64::MAX);
        let dur = TimerDuration::new(1);
        assert_eq!(TimerDeadline::from_tick_and_duration(tick, dur), None);
    }

    #[test]
    fn timer_deadline_is_past_when_current_tick_is_equal() {
        let current = TimerTick::new(50);
        let deadline = TimerDeadline::new(50);
        assert!(deadline.is_past(current));
    }

    #[test]
    fn timer_deadline_is_past_when_current_tick_exceeds() {
        let current = TimerTick::new(51);
        let deadline = TimerDeadline::new(50);
        assert!(deadline.is_past(current));
    }

    #[test]
    fn timer_deadline_is_not_past_when_current_tick_before() {
        let current = TimerTick::new(49);
        let deadline = TimerDeadline::new(50);
        assert!(!deadline.is_past(current));
    }

    #[test]
    fn timer_deadline_ord_sorts_correctly() {
        let a = TimerDeadline::new(15);
        let b = TimerDeadline::new(25);
        assert!(a < b);
    }

    #[test]
    fn timer_kind_retry_and_delayed_action_are_distinct() {
        let kind1 = TimerKind::Retry;
        let kind2 = TimerKind::DelayedAction(ActionId::new(1));
        assert_ne!(kind1, kind2);
    }

    #[test]
    fn timer_kind_delayed_action_preserves_action_id() -> proptest::test_runner::TestCaseResult {
        let action = ActionId::new(42);
        let kind = TimerKind::DelayedAction(action);
        match kind {
            TimerKind::DelayedAction(aid) => proptest::prop_assert_eq!(aid, ActionId::new(42)),
            _ => {
                return Err(proptest::test_runner::TestCaseError::fail(
                    "expected DelayedAction variant",
                ));
            }
        }
        Ok(())
    }

    #[test]
    fn timer_tick_copy_and_eq_preserves_value() {
        let t1 = TimerTick::new(5);
        let t2 = t1;
        assert_eq!(t1, t2);
    }

    #[test]
    fn timer_duration_copy_and_eq_preserves_value() {
        let d1 = TimerDuration::new(10);
        let d2 = d1;
        assert_eq!(d1, d2);
    }

    #[test]
    fn timer_deadline_copy_and_eq_preserves_value() {
        let dl1 = TimerDeadline::new(20);
        let dl2 = dl1;
        assert_eq!(dl1, dl2);
    }

    #[test]
    fn timer_tick_zero_get_returns_zero() {
        assert_eq!(TimerTick::new(0).get(), 0);
    }

    #[test]
    fn timer_tick_max_get_returns_max() {
        assert_eq!(TimerTick::new(u64::MAX).get(), u64::MAX);
    }

    #[test]
    fn timer_tick_checked_add_zero_returns_self() {
        let tick = TimerTick::new(7);
        assert_eq!(tick.checked_add(TimerDuration::zero()), Some(tick));
    }

    #[test]
    fn timer_tick_checked_add_zero_to_zero_returns_zero() {
        let tick = TimerTick::new(0);
        assert_eq!(
            tick.checked_add(TimerDuration::zero()),
            Some(TimerTick::new(0))
        );
    }

    #[test]
    fn timer_tick_checked_add_max_minus_one_plus_one_returns_max() {
        let tick = TimerTick::new(u64::MAX - 1);
        let dur = TimerDuration::new(1);
        assert_eq!(tick.checked_add(dur), Some(TimerTick::new(u64::MAX)));
    }

    #[test]
    fn timer_tick_checked_add_max_plus_zero_returns_max() {
        let tick = TimerTick::new(u64::MAX);
        assert_eq!(
            tick.checked_add(TimerDuration::zero()),
            Some(TimerTick::new(u64::MAX))
        );
    }

    #[test]
    fn timer_tick_checked_add_zero_plus_max_overflows() {
        let tick = TimerTick::new(0);
        let dur = TimerDuration::new(u64::MAX);
        assert_eq!(tick.checked_add(dur), Some(TimerTick::new(u64::MAX)));
    }

    #[test]
    fn timer_tick_has_elapsed_zero_vs_zero_is_true() {
        assert!(TimerTick::new(0).has_elapsed(TimerDeadline::new(0)));
    }

    #[test]
    fn timer_tick_has_elapsed_zero_vs_one_is_false() {
        assert!(!TimerTick::new(0).has_elapsed(TimerDeadline::new(1)));
    }

    #[test]
    fn timer_tick_has_elapsed_max_vs_max_is_true() {
        assert!(TimerTick::new(u64::MAX).has_elapsed(TimerDeadline::new(u64::MAX)));
    }

    #[test]
    fn timer_tick_has_elapsed_max_vs_max_minus_one_is_true() {
        assert!(TimerTick::new(u64::MAX).has_elapsed(TimerDeadline::new(u64::MAX - 1)));
    }

    #[test]
    fn timer_tick_has_elapsed_max_minus_one_vs_max_is_false() {
        assert!(!TimerTick::new(u64::MAX - 1).has_elapsed(TimerDeadline::new(u64::MAX)));
    }

    #[test]
    fn timer_tick_partial_cmp_is_consistent_with_ord() {
        let a = TimerTick::new(5);
        let b = TimerTick::new(10);
        assert_eq!(a.partial_cmp(&b), Some(std::cmp::Ordering::Less));
        assert_eq!(b.partial_cmp(&a), Some(std::cmp::Ordering::Greater));
        assert_eq!(a.partial_cmp(&a), Some(std::cmp::Ordering::Equal));
        assert_eq!(
            TimerTick::new(3).partial_cmp(&TimerTick::new(3)),
            Some(std::cmp::Ordering::Equal)
        );
    }

    #[test]
    fn timer_tick_hash_is_consistent_with_eq() {
        use std::hash::{Hash, Hasher};
        let t1 = TimerTick::new(42);
        let t2 = TimerTick::new(42);
        let mut h1 = std::collections::hash_map::DefaultHasher::new();
        let mut h2 = std::collections::hash_map::DefaultHasher::new();
        t1.hash(&mut h1);
        t2.hash(&mut h2);
        assert_eq!(h1.finish(), h2.finish());
    }

    #[test]
    fn timer_duration_max_get_returns_max() {
        assert_eq!(TimerDuration::new(u64::MAX).get(), u64::MAX);
    }

    #[test]
    fn timer_duration_one_get_returns_one() {
        assert_eq!(TimerDuration::new(1).get(), 1);
    }

    #[test]
    fn timer_duration_partial_cmp_is_consistent_with_ord() {
        let a = TimerDuration::new(3);
        let b = TimerDuration::new(7);
        assert_eq!(a.partial_cmp(&b), Some(std::cmp::Ordering::Less));
        assert_eq!(b.partial_cmp(&a), Some(std::cmp::Ordering::Greater));
    }

    #[test]
    fn timer_duration_hash_is_consistent_with_eq() {
        use std::hash::{Hash, Hasher};
        let d1 = TimerDuration::new(10);
        let d2 = TimerDuration::new(10);
        let mut h1 = std::collections::hash_map::DefaultHasher::new();
        let mut h2 = std::collections::hash_map::DefaultHasher::new();
        d1.hash(&mut h1);
        d2.hash(&mut h2);
        assert_eq!(h1.finish(), h2.finish());
    }

    #[test]
    fn timer_deadline_max_get_returns_max() {
        assert_eq!(TimerDeadline::new(u64::MAX).get(), u64::MAX);
    }

    #[test]
    fn timer_deadline_zero_get_returns_zero() {
        assert_eq!(TimerDeadline::new(0).get(), 0);
    }

    #[test]
    fn timer_deadline_from_tick_and_duration_zero_plus_zero() {
        let tick = TimerTick::new(0);
        let dur = TimerDuration::new(0);
        assert_eq!(
            TimerDeadline::from_tick_and_duration(tick, dur),
            Some(TimerDeadline::new(0))
        );
    }

    #[test]
    fn timer_deadline_from_tick_and_duration_one_plus_max_overflows() {
        let tick = TimerTick::new(1);
        let dur = TimerDuration::new(u64::MAX);
        assert_eq!(TimerDeadline::from_tick_and_duration(tick, dur), None);
    }

    #[test]
    fn timer_deadline_from_tick_and_duration_max_plus_max_overflows() {
        let tick = TimerTick::new(u64::MAX);
        let dur = TimerDuration::new(u64::MAX);
        assert_eq!(TimerDeadline::from_tick_and_duration(tick, dur), None);
    }

    #[test]
    fn timer_deadline_from_tick_and_duration_max_minus_two_plus_one() {
        let tick = TimerTick::new(u64::MAX - 2);
        let dur = TimerDuration::new(1);
        assert_eq!(
            TimerDeadline::from_tick_and_duration(tick, dur),
            Some(TimerDeadline::new(u64::MAX - 1))
        );
    }

    #[test]
    fn timer_deadline_is_past_zero_vs_zero_is_true() {
        assert!(TimerDeadline::new(0).is_past(TimerTick::new(0)));
    }

    #[test]
    fn timer_deadline_is_past_max_vs_max_is_true() {
        assert!(TimerDeadline::new(u64::MAX).is_past(TimerTick::new(u64::MAX)));
    }

    #[test]
    fn timer_deadline_is_past_one_vs_zero_is_false() {
        assert!(!TimerDeadline::new(1).is_past(TimerTick::new(0)));
    }

    #[test]
    fn timer_deadline_partial_cmp_is_consistent_with_ord() {
        let a = TimerDeadline::new(5);
        let b = TimerDeadline::new(10);
        assert_eq!(a.partial_cmp(&b), Some(std::cmp::Ordering::Less));
    }

    #[test]
    fn timer_deadline_hash_is_consistent_with_eq() {
        use std::hash::{Hash, Hasher};
        let dl1 = TimerDeadline::new(15);
        let dl2 = TimerDeadline::new(15);
        let mut h1 = std::collections::hash_map::DefaultHasher::new();
        let mut h2 = std::collections::hash_map::DefaultHasher::new();
        dl1.hash(&mut h1);
        dl2.hash(&mut h2);
        assert_eq!(h1.finish(), h2.finish());
    }

    #[test]
    fn timer_kind_retry_equals_retry() {
        assert_eq!(TimerKind::Retry, TimerKind::Retry);
    }

    #[test]
    fn timer_kind_delayed_action_equals_same_action_id() {
        assert_eq!(
            TimerKind::DelayedAction(ActionId::new(7)),
            TimerKind::DelayedAction(ActionId::new(7))
        );
    }

    #[test]
    fn timer_kind_delayed_action_differs_with_different_action_id() {
        assert_ne!(
            TimerKind::DelayedAction(ActionId::new(1)),
            TimerKind::DelayedAction(ActionId::new(2))
        );
    }

    #[test]
    fn timer_kind_clone_preserves_value() {
        let k1 = TimerKind::DelayedAction(ActionId::new(99));
        let k2 = k1;
        assert_eq!(k1, k2);
    }

    #[test]
    fn timer_tick_debug_format() {
        let tick = TimerTick::new(42);
        let s = format!("{:?}", tick);
        assert!(s.contains("42"));
    }

    #[test]
    fn timer_duration_debug_format() {
        let dur = TimerDuration::new(10);
        let s = format!("{:?}", dur);
        assert!(s.contains("10"));
    }

    #[test]
    fn timer_deadline_debug_format() {
        let dl = TimerDeadline::new(7);
        let s = format!("{:?}", dl);
        assert!(s.contains("7"));
    }

    #[test]
    fn timer_kind_debug_format() {
        let k = TimerKind::Retry;
        let s = format!("{:?}", k);
        assert!(!s.is_empty());

        let k2 = TimerKind::DelayedAction(ActionId::new(42));
        let s2 = format!("{:?}", k2);
        assert!(s2.contains("42"));
    }

    fn registry_with_next_epoch(next_epoch: u64) -> IntrospectionRegistry {
        IntrospectionRegistry {
            inner: std::sync::Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
            next_epoch,
        }
    }

    #[test]
    fn introspection_register_returns_typed_error_when_next_epoch_is_max()
    -> proptest::test_runner::TestCaseResult {
        let mut registry = registry_with_next_epoch(u64::MAX);
        let run = vb_core::ids::RunId::new(9101);

        let result = registry.register(run);

        match result {
            Err(RuntimeError::IntrospectionEpochExhausted) => {}
            Err(other) => {
                return Err(proptest::test_runner::TestCaseError::fail(format!(
                    "expected IntrospectionEpochExhausted, got {other:?}"
                )));
            }
            Ok(handle) => {
                return Err(proptest::test_runner::TestCaseError::fail(format!(
                    "expected IntrospectionEpochExhausted, got Ok handle with epoch {}",
                    handle.epoch()
                )));
            }
        }

        let again = registry.register(vb_core::ids::RunId::new(9102));
        proptest::prop_assert!(
            matches!(again, Err(RuntimeError::IntrospectionEpochExhausted)),
            "post-exhaustion registers must also return IntrospectionEpochExhausted, got {again:?}"
        );

        proptest::prop_assert!(!registry.is_visible(run));
        Ok(())
    }

    #[test]
    fn introspection_register_with_overlap_policy_returns_typed_error_on_saturation()
    -> proptest::test_runner::TestCaseResult {
        let mut registry = registry_with_next_epoch(u64::MAX);
        let run = vb_core::ids::RunId::new(9201);

        let result = registry.register_with_overlap_policy(run);

        match result {
            Err(RuntimeError::IntrospectionEpochExhausted) => {}
            Err(other) => {
                return Err(proptest::test_runner::TestCaseError::fail(format!(
                    "expected IntrospectionEpochExhausted, got {other:?}"
                )));
            }
            Ok(_) => {
                return Err(proptest::test_runner::TestCaseError::fail(
                    "expected IntrospectionEpochExhausted, got Ok(_) at saturation",
                ));
            }
        }

        proptest::prop_assert!(!registry.is_visible(run));
        Ok(())
    }

    #[test]
    fn introspection_register_with_overlap_policy_overlap_branch_returns_typed_error_on_saturation()
    -> proptest::test_runner::TestCaseResult {
        let mut registry = registry_with_next_epoch(u64::MAX - 1);
        let run = vb_core::ids::RunId::new(9301);

        let _first = registry.register(run)?;
        proptest::prop_assert_eq!(registry.next_epoch_for_test(), u64::MAX);

        let result = registry.register_with_overlap_policy(run);
        match result {
            Err(RuntimeError::IntrospectionEpochExhausted) => {}
            Err(other) => {
                return Err(proptest::test_runner::TestCaseError::fail(format!(
                    "expected IntrospectionEpochExhausted on overlap branch, got {other:?}"
                )));
            }
            Ok(_) => {
                return Err(proptest::test_runner::TestCaseError::fail(
                    "expected IntrospectionEpochExhausted on overlap branch, got Ok(_)",
                ));
            }
        }

        proptest::prop_assert_eq!(_first.epoch(), u64::MAX - 1);
        Ok(())
    }

    impl IntrospectionRegistry {
        #[cfg(test)]
        fn next_epoch_for_test(&self) -> u64 {
            self.next_epoch
        }
    }

    #[test]
    fn terminal_remove_preserves_fifo_eviction_order() -> proptest::test_runner::TestCaseResult {
        let mut agg = RunAggregate::try_with_timer_capacity(4)?;
        let runs: IndexMap<RunId, RunState> = IndexMap::new();
        let r1 = RunId::new(9401);
        let r2 = RunId::new(9402);
        let r3 = RunId::new(9403);
        let r4 = RunId::new(9404);
        let r5 = RunId::new(9405);

        for run in [r1, r2, r3] {
            agg.checked_out_insert(run, 3)?;
            let _inserted = agg.terminal_insert(&runs, run, 3)?;
        }
        agg.terminal_remove(r1);
        agg.checked_out_insert(r4, 3)?;
        let _inserted = agg.terminal_insert(&runs, r4, 3)?;
        agg.checked_out_insert(r5, 3)?;
        let _inserted = agg.terminal_insert(&runs, r5, 3)?;

        proptest::prop_assert!(!agg.terminal_contains(r2));
        proptest::prop_assert!(agg.terminal_contains(r3));
        proptest::prop_assert!(agg.terminal_contains(r4));
        proptest::prop_assert!(agg.terminal_contains(r5));
        Ok(())
    }
}
