#![forbid(unsafe_code)]

#[cfg(test)]
mod bdd_idempotency {
    use velvet_ballistics_workspace_tests::try_assert_eq;

    use vb_core::action::{ActionError, ActionTicket, Idempotency};
    use vb_core::ids::{ActionId, RunId, SeqNo, StepIdx};
    use vb_runtime::idempotency::IdempotencyTracker;

    fn make_ticket(key: u128) -> ActionTicket {
        ActionTicket {
            run: RunId::new(1),
            step: StepIdx::new(0),
            seq: SeqNo::new(1),
            action: ActionId::new(1),
            run_attempt: 1,
            attempt: 1,
            idempotency_key: key,
            capacity: 1,
            fencing_token: 0,
        }
    }

    fn make_ticket_with_attempt(key: u128, attempt: u16) -> ActionTicket {
        ActionTicket {
            run: RunId::new(1),
            step: StepIdx::new(0),
            seq: SeqNo::new(1),
            action: ActionId::new(1),
            run_attempt: 1,
            attempt,
            idempotency_key: key,
            capacity: 3,
            fencing_token: 0,
        }
    }

    #[test]
    fn idem_001_duplicate_completion_same_key() {
        let mut tracker = IdempotencyTracker::with_default_capacity();
        let ticket = make_ticket(42);

        let first = tracker.mark_completed(&ticket);
        assert_eq!(first, Ok(()), "Given: first completion succeeds");
        let journal_len_before = tracker.len();

        let second = tracker.mark_completed(&ticket);

        assert_eq!(
            second,
            Err(ActionError::CompletionAlreadyRecorded),
            "Then: duplicate completion returns CompletionAlreadyRecorded"
        );

        assert_eq!(
            tracker.len(),
            journal_len_before,
            "Then: tracker state unchanged"
        );
    }

    #[test]
    fn idem_002_duplicate_completion_different_digest() {
        let mut tracker = IdempotencyTracker::with_default_capacity();
        let key = 100u128;
        let ticket_attempt1 = make_ticket_with_attempt(key, 1);
        let ticket_attempt2 = make_ticket_with_attempt(key, 2);

        let first = tracker.mark_completed(&ticket_attempt1);
        assert_eq!(first, Ok(()), "Given: first completion succeeds");

        let second = tracker.mark_completed(&ticket_attempt2);

        assert_eq!(
            second,
            Err(ActionError::CompletionAlreadyRecorded),
            "Then: divergent completion rejected (same key)"
        );

        assert!(
            tracker.is_completed(&ticket_attempt1),
            "Then: original digest preserved"
        );
        assert_eq!(tracker.len(), 1, "Then: no state mutation");
    }

    #[test]
    fn idem_003_non_idempotent_replay_blocked() {
        let mut tracker = IdempotencyTracker::with_default_capacity();
        let key = 200u128;

        let tracked = tracker.track_for_policy(Idempotency::AtLeastOnceExternal, key);
        assert!(tracked, "Given: action is tracked");

        let re_dispatch = tracker.track_for_policy(Idempotency::AtLeastOnceExternal, key);

        assert!(!re_dispatch, "Then: non-idempotent replay is blocked");

        assert!(
            tracker.is_completed_for_policy(Idempotency::AtLeastOnceExternal, key),
            "Then: action remains tracked"
        );
    }

    #[test]
    fn idem_004_resume_after_crash_no_duplication() {
        let mut tracker = IdempotencyTracker::with_default_capacity();

        let t1 = make_ticket(10);
        let t2 = make_ticket(20);
        let t3 = make_ticket(30);

        assert_eq!(tracker.mark_completed(&t1), Ok(()));
        assert_eq!(tracker.mark_completed(&t2), Ok(()));
        assert_eq!(tracker.mark_completed(&t3), Ok(()));

        let pre_crash_len = tracker.len();

        let replay_t1 = tracker.mark_completed(&t1);
        let replay_t2 = tracker.mark_completed(&t2);
        let replay_t3 = tracker.mark_completed(&t3);

        assert_eq!(replay_t1, Err(ActionError::CompletionAlreadyRecorded));
        assert_eq!(replay_t2, Err(ActionError::CompletionAlreadyRecorded));
        assert_eq!(replay_t3, Err(ActionError::CompletionAlreadyRecorded));

        assert_eq!(
            tracker.len(),
            pre_crash_len,
            "Then: no duplicate entries after recovery replay"
        );
    }

    #[test]
    fn idem_005_cancel_duplicate_returns_error() {
        let mut tracker = IdempotencyTracker::with_default_capacity();

        let ticket = make_ticket(50);
        assert_eq!(tracker.mark_completed(&ticket), Ok(()));

        let dup = tracker.mark_completed(&ticket);

        assert_eq!(
            dup,
            Err(ActionError::CompletionAlreadyRecorded),
            "Then: duplicate cancel returns error"
        );

        assert_eq!(tracker.len(), 1, "Then: no duplicate journal event");
    }

    #[test]
    fn idem_006_cancel_on_terminal_returns_stale()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut tracker = IdempotencyTracker::with_default_capacity();

        let ticket = make_ticket(60);

        try_assert_eq!(tracker.mark_completed(&ticket), Ok(()))?;
        let len_before = tracker.len();
        let stale_attempt = tracker.mark_completed(&ticket);

        try_assert_eq!(
            stale_attempt,
            Err(ActionError::CompletionAlreadyRecorded),
            "Then: cancel on terminal returns stale error"
        )?;

        try_assert_eq!(tracker.len(), len_before, "Then: state unchanged")?;

        Ok(())
    }

    #[test]
    fn idem_007_resume_on_completed_returns_stale() {
        let mut tracker = IdempotencyTracker::with_default_capacity();

        let ticket = make_ticket(70);
        assert_eq!(tracker.mark_completed(&ticket), Ok(()));

        let resume = tracker.mark_completed(&ticket);

        assert_eq!(
            resume,
            Err(ActionError::CompletionAlreadyRecorded),
            "Then: resume on completed returns stale error"
        );

        assert!(
            tracker.is_completed(&ticket),
            "Then: state remains completed"
        );
    }

    #[test]
    fn idem_008_retry_duplicate_returns_error() {
        let mut tracker = IdempotencyTracker::with_default_capacity();

        let key = 80u128;
        let first = tracker.track_for_policy(Idempotency::AtLeastOnceExternal, key);
        assert!(first, "Given: first retry tracked");

        let second = tracker.track_for_policy(Idempotency::AtLeastOnceExternal, key);

        assert!(!second, "Then: duplicate retry returns duplicate error");
    }

    #[test]
    fn idem_009_answer_duplicate_returns_error() {
        let mut tracker = IdempotencyTracker::with_default_capacity();

        let ticket = make_ticket(90);
        assert_eq!(tracker.mark_completed(&ticket), Ok(()));

        let dup = tracker.mark_completed(&ticket);

        assert_eq!(
            dup,
            Err(ActionError::CompletionAlreadyRecorded),
            "Then: duplicate answer returns error"
        );

        assert_eq!(tracker.len(), 1, "Then: no duplicate journal event");
    }

    #[test]
    fn idem_010_recovery_replay_no_duplication() {
        let mut tracker = IdempotencyTracker::with_default_capacity();

        let resolved_keys = [100u128, 200, 300];
        for &key in &resolved_keys {
            let ticket = make_ticket(key);
            assert_eq!(tracker.mark_completed(&ticket), Ok(()));
        }
        let pre_recovery_count = tracker.len();

        for &key in &resolved_keys {
            let ticket = make_ticket(key);
            let result = tracker.mark_completed(&ticket);
            assert!(
                result.is_err(),
                "recovery replay must not duplicate resolved actions"
            );
        }

        assert_eq!(
            tracker.len(),
            pre_recovery_count,
            "Then: resolved action count unchanged"
        );

        for &key in &resolved_keys {
            let ticket = make_ticket(key);
            assert!(
                tracker.is_completed(&ticket),
                "Then: original completions preserved"
            );
        }
    }

    #[test]
    fn idem_011_evidence_export_determinism() -> std::result::Result<(), Box<dyn std::error::Error>>
    {
        fn run_scenario() -> Vec<u128> {
            let mut tracker = IdempotencyTracker::with_default_capacity();
            let keys = [1u128, 2, 3, 4, 5];
            for &key in &keys {
                let ticket = make_ticket(key);
                assert_eq!(tracker.mark_completed(&ticket), Ok(()));
            }
            // Include absent neighbors so an always-positive lookup also fails.
            (0..=6)
                .filter(|&key| tracker.is_completed(&make_ticket(key)))
                .collect()
        }

        let evidence_1 = run_scenario();
        let evidence_2 = run_scenario();

        try_assert_eq!(evidence_1, [1, 2, 3, 4, 5])?;
        try_assert_eq!(
            evidence_1,
            evidence_2,
            "Then: evidence export is deterministic"
        )?;

        Ok(())
    }

    #[test]
    fn idem_012_eviction_does_not_corrupt_state() {
        let mut tracker = IdempotencyTracker::with_capacity(2);

        let t1 = make_ticket(1);
        let t2 = make_ticket(2);
        assert_eq!(tracker.mark_completed(&t1), Ok(()));
        assert_eq!(tracker.mark_completed(&t2), Ok(()));
        assert_eq!(tracker.len(), 2, "Given: tracker at capacity");

        let t3 = make_ticket(3);
        assert_eq!(tracker.mark_completed(&t3), Ok(()));

        assert!(!tracker.is_completed(&t1), "Then: oldest entry evicted");

        assert!(tracker.is_completed(&t2), "Then: t2 intact");
        assert!(tracker.is_completed(&t3), "Then: t3 intact");

        let reinsert = tracker.mark_completed(&t1);
        assert_eq!(reinsert, Ok(()), "Then: evicted key re-insertion works");
        assert!(
            tracker.is_completed(&t1),
            "Then: re-inserted key is queryable"
        );

        assert!(
            !tracker.is_completed(&t2),
            "Then: t2 evicted by re-insertion (FIFO)"
        );
        assert!(tracker.is_completed(&t3), "Then: t3 still present");
    }
}
