#[cfg(test)]
mod unit_tests {
    use super::*;
    use vb_core::ids::{ActionId, RunId, SeqNo, StepIdx};

    fn make_ticket(seq: u32) -> ActionTicket {
        ActionTicket {
            run: RunId::new(1),
            step: StepIdx::new(0),
            seq: SeqNo::new(u64::from(seq)),
            action: ActionId::new(1),
            run_attempt: 1,
            attempt: 1,
            idempotency_key: seq as u128,
            capacity: 1,
            fencing_token: 0,
        }
    }

    #[test]
    fn bounded_action_queue_new_with_capacity_stores_capacity()
    -> proptest::test_runner::TestCaseResult {
        let queue = BoundedActionCompletionQueue::new(10)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        proptest::prop_assert_eq!(queue.capacity(), 10);
        Ok(())
    }

    #[test]
    fn bounded_action_queue_new_is_empty() -> proptest::test_runner::TestCaseResult {
        let queue = BoundedActionCompletionQueue::new(5)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        proptest::prop_assert_eq!(queue.len(), 0);
        proptest::prop_assert_eq!((queue.is_empty(), queue.dequeue()), (true, None));
        Ok(())
    }

    #[test]
    fn bounded_action_queue_new_with_zero_capacity_returns_error() {
        let result = BoundedActionCompletionQueue::new(0);
        assert!(matches!(
            result,
            Err(ActionQueueError::InvalidCapacity {
                requested: 0,
                reason: InvalidActionQueueCapacity::Zero,
            })
        ));
    }

    #[test]
    fn bounded_action_queue_new_with_max_capacity_succeeds() -> proptest::test_runner::TestCaseResult
    {
        let queue = BoundedActionCompletionQueue::new(MAX_ACTION_COMPLETION_QUEUE_CAPACITY)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        proptest::prop_assert_eq!(queue.capacity(), MAX_ACTION_COMPLETION_QUEUE_CAPACITY);
        Ok(())
    }

    #[test]
    fn bounded_action_queue_new_above_max_capacity_returns_error() {
        let requested = MAX_ACTION_COMPLETION_QUEUE_CAPACITY + 1;
        let result = BoundedActionCompletionQueue::new(requested);
        assert!(matches!(
            result,
            Err(ActionQueueError::InvalidCapacity {
                requested: value,
                reason: InvalidActionQueueCapacity::AboveMaximum {
                    maximum,
                },
            }) if value == requested && maximum == MAX_ACTION_COMPLETION_QUEUE_CAPACITY
        ));
    }

    #[test]
    fn bounded_action_queue_with_backpressure_rejects_zero_capacity() {
        let result = BoundedActionCompletionQueue::with_backpressure(0);
        assert!(matches!(
            result,
            Err(ActionQueueError::InvalidCapacity {
                requested: 0,
                reason: InvalidActionQueueCapacity::Zero,
            })
        ));
    }

    #[test]
    fn bounded_action_queue_with_backpressure_rejects_above_max_capacity() {
        let requested = MAX_ACTION_COMPLETION_QUEUE_CAPACITY + 1;
        let result = BoundedActionCompletionQueue::with_backpressure(requested);
        assert!(matches!(
            result,
            Err(ActionQueueError::InvalidCapacity {
                requested: value,
                reason: InvalidActionQueueCapacity::AboveMaximum { maximum },
            }) if value == requested && maximum == MAX_ACTION_COMPLETION_QUEUE_CAPACITY
        ));
    }

    #[test]
    fn bounded_action_queue_preallocates_vecdeque_to_validated_capacity()
    -> proptest::test_runner::TestCaseResult {
        let queue = BoundedActionCompletionQueue::new(13)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        let inner = queue.inner.lock()?;
        proptest::prop_assert_eq!(inner.items.capacity(), 13);
        Ok(())
    }

    #[test]
    fn bounded_action_queue_enqueue_single_item_succeeds() -> proptest::test_runner::TestCaseResult
    {
        let queue = BoundedActionCompletionQueue::new(3)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        let ticket = make_ticket(0);
        let result = queue.enqueue(ticket);
        proptest::prop_assert_eq!(result, Ok(()));
        Ok(())
    }

    #[test]
    fn bounded_action_queue_enqueue_at_capacity_returns_queue_full_error()
    -> proptest::test_runner::TestCaseResult {
        let queue = BoundedActionCompletionQueue::new(3)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        for i in 0..3 {
            queue.enqueue(make_ticket(i)).map_err(|error| {
                proptest::test_runner::TestCaseError::fail(format!("{error:?}"))
            })?;
        }
        let result = queue.enqueue(make_ticket(100));
        proptest::prop_assert!(
            matches!(
                result,
                Err(ActionQueueError::QueueFull { capacity }) if capacity.get() == 3
            ),
            "assertion failed: {}",
            stringify!(matches!(
                result,
                Err(ActionQueueError::QueueFull { capacity }) if capacity.get() == 3
            ))
        );
        Ok(())
    }

    #[test]
    fn bounded_action_queue_dequeue_from_empty_returns_none()
    -> proptest::test_runner::TestCaseResult {
        let queue = BoundedActionCompletionQueue::new(4)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        let result = queue.dequeue();
        proptest::prop_assert_eq!(result, None);
        Ok(())
    }

    #[test]
    fn bounded_action_queue_dequeue_returns_fifo_order() -> proptest::test_runner::TestCaseResult {
        let queue = BoundedActionCompletionQueue::new(3)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        queue
            .enqueue(make_ticket(0))
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        queue
            .enqueue(make_ticket(1))
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        queue
            .enqueue(make_ticket(2))
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;

        proptest::prop_assert_eq!(queue.dequeue().map(|t| t.seq.get()), Some(0));
        proptest::prop_assert_eq!(queue.dequeue().map(|t| t.seq.get()), Some(1));
        proptest::prop_assert_eq!(queue.dequeue().map(|t| t.seq.get()), Some(2));
        Ok(())
    }

    #[test]
    fn bounded_action_queue_remaining_capacity_decrements_after_enqueue()
    -> proptest::test_runner::TestCaseResult {
        let queue = BoundedActionCompletionQueue::new(8)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        proptest::prop_assert_eq!(queue.remaining_capacity(), 8);
        queue
            .enqueue(make_ticket(0))
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        proptest::prop_assert_eq!(queue.remaining_capacity(), 7);
        Ok(())
    }

    #[test]
    fn bounded_action_queue_remaining_capacity_increments_after_dequeue()
    -> proptest::test_runner::TestCaseResult {
        let queue = BoundedActionCompletionQueue::new(8)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        queue
            .enqueue(make_ticket(0))
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        queue
            .enqueue(make_ticket(1))
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        proptest::prop_assert_eq!(queue.remaining_capacity(), 6);
        let _ = queue.dequeue();
        proptest::prop_assert_eq!(queue.remaining_capacity(), 7);
        Ok(())
    }

    #[test]
    fn bounded_action_queue_invariant_len_plus_remaining_equals_capacity()
    -> proptest::test_runner::TestCaseResult {
        let queue = BoundedActionCompletionQueue::new(7)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        proptest::prop_assert_eq!(queue.len() + queue.remaining_capacity(), 7);
        queue
            .enqueue(make_ticket(0))
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        proptest::prop_assert_eq!(queue.len() + queue.remaining_capacity(), 7);
        let _ = queue.dequeue();
        proptest::prop_assert_eq!(queue.len() + queue.remaining_capacity(), 7);
        Ok(())
    }

    #[test]
    fn action_queue_emits_backpressure_warning_at_80_percent_capacity()
    -> proptest::test_runner::TestCaseResult {
        let capacity = 10;
        let (queue, rx) = BoundedActionCompletionQueue::with_backpressure(capacity)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;

        for i in 0..7 {
            queue.enqueue(make_ticket(i)).map_err(|error| {
                proptest::test_runner::TestCaseError::fail(format!("{error:?}"))
            })?;
        }
        proptest::prop_assert_eq!(rx.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty));

        queue
            .enqueue(make_ticket(7))
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;

        let warning = rx.recv_timeout(std::time::Duration::from_millis(100));
        proptest::prop_assert_eq!(
            warning,
            Ok(BackpressureWarning {
                depth: 8,
                capacity: 10
            }),
            "backpressure warning must fire at exactly 80% capacity (depth=8, cap=10)"
        );
        Ok(())
    }

    #[test]
    fn action_queue_emits_backpressure_warning_at_80_percent_capacity_var_20()
    -> proptest::test_runner::TestCaseResult {
        let capacity = 20;
        let (queue, rx) = BoundedActionCompletionQueue::with_backpressure(capacity)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;

        for i in 0..15 {
            queue.enqueue(make_ticket(i)).map_err(|error| {
                proptest::test_runner::TestCaseError::fail(format!("{error:?}"))
            })?;
        }
        proptest::prop_assert_eq!(rx.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty));

        queue
            .enqueue(make_ticket(15))
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;

        let warning = rx.recv_timeout(std::time::Duration::from_millis(100));
        proptest::prop_assert_eq!(
            warning,
            Ok(BackpressureWarning {
                depth: 16,
                capacity: 20
            }),
            "backpressure warning must fire at exactly 80% capacity (depth=16, cap=20)"
        );
        Ok(())
    }

    #[test]
    fn action_queue_no_warning_before_80_percent_capacity() -> proptest::test_runner::TestCaseResult
    {
        let capacity = 10;
        let (queue, rx) = BoundedActionCompletionQueue::with_backpressure(capacity)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;

        for i in 0..7 {
            queue.enqueue(make_ticket(i)).map_err(|error| {
                proptest::test_runner::TestCaseError::fail(format!("{error:?}"))
            })?;
        }

        proptest::prop_assert_eq!(
            rx.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Empty),
            "no backpressure warning at 70% capacity (7/10)"
        );

        proptest::prop_assert_eq!(queue.len(), 7);
        proptest::prop_assert_eq!(queue.remaining_capacity(), 3);
        Ok(())
    }

    #[test]
    fn action_queue_no_warning_at_79_percent_capacity() -> proptest::test_runner::TestCaseResult {
        let capacity = 19;
        let (queue, rx) = BoundedActionCompletionQueue::with_backpressure(capacity)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;

        for i in 0..15 {
            queue.enqueue(make_ticket(i)).map_err(|error| {
                proptest::test_runner::TestCaseError::fail(format!("{error:?}"))
            })?;
        }

        let warning = rx.recv_timeout(std::time::Duration::from_millis(100));
        proptest::prop_assert_eq!(
            warning,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout),
            "no warning should fire below the ceiling-of-80% threshold (depth=15, threshold=16)"
        );
        Ok(())
    }

    #[test]
    fn action_queue_backpressure_warning_fires_once_per_enqueue_at_threshold()
    -> proptest::test_runner::TestCaseResult {
        let capacity = 10;
        let (queue, rx) = BoundedActionCompletionQueue::with_backpressure(capacity)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;

        for i in 0..7 {
            queue.enqueue(make_ticket(i)).map_err(|error| {
                proptest::test_runner::TestCaseError::fail(format!("{error:?}"))
            })?;
        }
        proptest::prop_assert_eq!(rx.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty));

        queue
            .enqueue(make_ticket(7))
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        proptest::prop_assert_eq!(
            rx.recv_timeout(std::time::Duration::from_millis(100)),
            Ok(BackpressureWarning {
                depth: 8,
                capacity: 10
            })
        );

        queue
            .enqueue(make_ticket(8))
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        proptest::prop_assert_eq!(
            rx.recv_timeout(std::time::Duration::from_millis(100)),
            Ok(BackpressureWarning {
                depth: 9,
                capacity: 10
            })
        );

        let _ = queue.dequeue();
        let _ = queue.dequeue();
        proptest::prop_assert_eq!(queue.len(), 7);

        queue
            .enqueue(make_ticket(100))
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        proptest::prop_assert_eq!(
            rx.recv_timeout(std::time::Duration::from_millis(100)),
            Ok(BackpressureWarning {
                depth: 8,
                capacity: 10
            })
        );
        Ok(())
    }

    #[test]
    fn action_queue_invariant_len_never_exceeds_capacity() -> proptest::test_runner::TestCaseResult
    {
        let capacities = [1, 2, 3, 5, 7, 10, 16, 100];
        for cap in capacities {
            let queue = BoundedActionCompletionQueue::new(cap).map_err(|error| {
                proptest::test_runner::TestCaseError::fail(format!("{error:?}"))
            })?;
            proptest::prop_assert_eq!(
                queue.len() <= queue.capacity(),
                true,
                "len() <= capacity() must hold at all times for capacity={}",
                cap
            );
            proptest::prop_assert_eq!(
                queue.len() + queue.remaining_capacity() == queue.capacity(),
                true,
                "len() + remaining_capacity() == capacity() must hold for capacity={}",
                cap
            );

            for i in 0..cap {
                queue
                    .enqueue(make_ticket(u32::try_from(i)?))
                    .map_err(|error| {
                        proptest::test_runner::TestCaseError::fail(format!("{error:?}"))
                    })?;
                proptest::prop_assert_eq!(
                    queue.len() <= queue.capacity(),
                    true,
                    "len() must not exceed capacity after enqueue {} for capacity={}",
                    i + 1,
                    cap
                );
            }

            proptest::prop_assert_eq!(
                queue.enqueue(make_ticket(255)),
                Err(ActionQueueError::QueueFull {
                    capacity: ActionQueueCapacity(cap)
                }),
                "enqueue at capacity must return QueueFull for capacity={}",
                cap
            );
            proptest::prop_assert_eq!(
                queue.len(),
                cap,
                "len must still equal capacity after rejected enqueue for capacity={}",
                cap
            );
        }
        Ok(())
    }

    #[test]
    fn action_queue_dequeue_returns_fifo_order() -> proptest::test_runner::TestCaseResult {
        let queue = BoundedActionCompletionQueue::new(5)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;

        for i in 0..5 {
            queue.enqueue(make_ticket(i)).map_err(|error| {
                proptest::test_runner::TestCaseError::fail(format!("{error:?}"))
            })?;
        }

        proptest::prop_assert_eq!(queue.dequeue().map(|t| t.seq.get()), Some(0));
        proptest::prop_assert_eq!(queue.dequeue().map(|t| t.seq.get()), Some(1));
        proptest::prop_assert_eq!(queue.dequeue().map(|t| t.seq.get()), Some(2));
        proptest::prop_assert_eq!(queue.dequeue().map(|t| t.seq.get()), Some(3));
        proptest::prop_assert_eq!(queue.dequeue().map(|t| t.seq.get()), Some(4));
        proptest::prop_assert_eq!(queue.dequeue(), None);
        Ok(())
    }

    #[test]
    fn action_queue_backpressure_no_warning_without_receiver()
    -> proptest::test_runner::TestCaseResult {
        let queue = BoundedActionCompletionQueue::new(10)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;

        for i in 0..8 {
            queue.enqueue(make_ticket(i)).map_err(|error| {
                proptest::test_runner::TestCaseError::fail(format!("{error:?}"))
            })?;
        }
        proptest::prop_assert_eq!(queue.len(), 8);
        Ok(())
    }
    #[test]
    fn backpressure_threshold_meets_documented_80_percent_vb_lxkqh() {
        let capacities: &[usize] = &[1, 2, 3, 5, 7, 9, 10, 20, 100, 1_000];
        for &c in capacities {
            let threshold = backpressure_threshold(ActionQueueCapacity(c));
            let floor_80pct = (c * 4) / 5;
            let ceiling_80pct = (c * 8).div_ceil(10);
            assert!(
                threshold >= floor_80pct,
                "threshold for capacity {c} must be >= 80% ({floor_80pct}); got {threshold}"
            );
            assert!(
                threshold >= ceiling_80pct,
                "threshold for capacity {c} must be >= ceil(80%) = {ceiling_80pct}; got {threshold}"
            );
        }

        assert_eq!(backpressure_threshold(ActionQueueCapacity(1)), 1);

        assert_eq!(backpressure_threshold(ActionQueueCapacity(100)), 80);

        let threshold_7 = backpressure_threshold(ActionQueueCapacity(7));
        assert!(
            threshold_7 >= 6,
            "capacity=7 must produce threshold >= 6 (ceiling of 80%); got {threshold_7}"
        );
    }

    #[test]
    fn backpressure_outcome_delivered_when_warning_sent() -> proptest::test_runner::TestCaseResult {
        let (queue, rx) = BoundedActionCompletionQueue::with_backpressure(10)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        for i in 0..7 {
            queue.enqueue(make_ticket(i)).map_err(|error| {
                proptest::test_runner::TestCaseError::fail(format!("{error:?}"))
            })?;
        }
        let (result, outcome) = queue.enqueue_with_backpressure_warning_outcome(make_ticket(7));
        proptest::prop_assert_eq!(result, Ok(()));
        proptest::prop_assert_eq!(outcome, BackpressureWarningOutcome::Delivered);
        let warning = rx.try_recv()?;
        proptest::prop_assert_eq!(warning.depth, 8);
        proptest::prop_assert_eq!(warning.capacity, 10);
        Ok(())
    }

    #[test]
    fn backpressure_outcome_not_sent_below_threshold() -> proptest::test_runner::TestCaseResult {
        let (queue, _rx) = BoundedActionCompletionQueue::with_backpressure(10)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        let (result, outcome) = queue.enqueue_with_backpressure_warning_outcome(make_ticket(0));
        proptest::prop_assert_eq!(result, Ok(()));
        proptest::prop_assert_eq!(outcome, BackpressureWarningOutcome::NotSent);
        Ok(())
    }

    #[test]
    fn backpressure_outcome_not_sent_without_channel() -> proptest::test_runner::TestCaseResult {
        let queue = BoundedActionCompletionQueue::new(5)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        for i in 0..3 {
            queue.enqueue(make_ticket(i)).map_err(|error| {
                proptest::test_runner::TestCaseError::fail(format!("{error:?}"))
            })?;
        }
        let (result, outcome) = queue.enqueue_with_backpressure_warning_outcome(make_ticket(3));
        proptest::prop_assert_eq!(result, Ok(()));
        proptest::prop_assert_eq!(outcome, BackpressureWarningOutcome::NotSent);
        Ok(())
    }

    #[test]
    fn backpressure_outcome_channel_disconnected_when_receiver_dropped()
    -> proptest::test_runner::TestCaseResult {
        let (queue, rx) = BoundedActionCompletionQueue::with_backpressure(10)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        drop(rx);
        for i in 0..7 {
            queue.enqueue(make_ticket(i)).map_err(|error| {
                proptest::test_runner::TestCaseError::fail(format!("{error:?}"))
            })?;
        }
        let (result, outcome) = queue.enqueue_with_backpressure_warning_outcome(make_ticket(7));
        proptest::prop_assert_eq!(result, Ok(()));
        proptest::prop_assert_eq!(outcome, BackpressureWarningOutcome::ChannelDisconnected);
        Ok(())
    }

    #[test]
    fn backpressure_outcome_channel_full_when_channel_bound_is_smaller()
    -> proptest::test_runner::TestCaseResult {
        let (tx, _rx) = std::sync::mpsc::sync_channel(1);
        let queue = BoundedActionCompletionQueue {
            inner: std::sync::Mutex::new(Inner {
                items: VecDeque::with_capacity(10),
            }),
            capacity: ActionQueueCapacity(10),
            backpressure_tx: Some(tx),
        };
        for i in 0..7 {
            queue.enqueue(make_ticket(i)).map_err(|error| {
                proptest::test_runner::TestCaseError::fail(format!("{error:?}"))
            })?;
        }
        let (first, first_outcome) =
            queue.enqueue_with_backpressure_warning_outcome(make_ticket(7));
        proptest::prop_assert_eq!(first, Ok(()));
        proptest::prop_assert_eq!(first_outcome, BackpressureWarningOutcome::Delivered);
        let (second, second_outcome) =
            queue.enqueue_with_backpressure_warning_outcome(make_ticket(8));
        proptest::prop_assert_eq!(second, Ok(()));
        proptest::prop_assert_eq!(second_outcome, BackpressureWarningOutcome::ChannelFull);
        Ok(())
    }

    #[test]
    fn backpressure_outcome_channel_full_via_public_api_cycling()
    -> proptest::test_runner::TestCaseResult {
        let (queue, _rx) = BoundedActionCompletionQueue::with_backpressure(10)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        let mut seq = 0;
        for _ in 0..8 {
            queue.enqueue(make_ticket(seq)).map_err(|error| {
                proptest::test_runner::TestCaseError::fail(format!("{error:?}"))
            })?;
            seq += 1;
        }
        let mut outcome = BackpressureWarningOutcome::Delivered;
        for expected in 0..10 {
            proptest::prop_assert_eq!(queue.dequeue(), Some(make_ticket(expected)));
            let (result, next) = queue.enqueue_with_backpressure_warning_outcome(make_ticket(seq));
            proptest::prop_assert_eq!(result, Ok(()));
            outcome = next;
            seq += 1;
        }
        proptest::prop_assert_eq!(outcome, BackpressureWarningOutcome::ChannelFull);
        Ok(())
    }

    #[test]
    fn backpressure_outcome_not_sent_on_queue_full() -> proptest::test_runner::TestCaseResult {
        let (queue, _rx) = BoundedActionCompletionQueue::with_backpressure(2)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        queue
            .enqueue(make_ticket(0))
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        queue
            .enqueue(make_ticket(1))
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        let (result, outcome) = queue.enqueue_with_backpressure_warning_outcome(make_ticket(2));
        proptest::prop_assert_eq!(
            result,
            Err(ActionQueueError::QueueFull {
                capacity: ActionQueueCapacity(2)
            })
        );
        proptest::prop_assert_eq!(outcome, BackpressureWarningOutcome::NotSent);
        Ok(())
    }
}
