use super::*;

fn ticket() -> ActionTicket {
    let run = RunId::new(8);
    let action = ActionId::new(2);
    let seq = vb_core::SeqNo::ZERO;
    ActionTicket {
        run,
        action,
        step: StepIdx::new(3),
        seq,
        run_attempt: 2,
        attempt: 1,
        idempotency_key: vb_core::action::compute_action_idempotency_key(run, 2, seq, action),
        capacity: 2,
        fencing_token: 0,
    }
}

fn divergence(result: RecoveryResult<()>, expected: &str) -> crate::test_assertions::TestResult {
    check_condition!(
        matches!(result, Err(RecoveryError::ReplayDivergence { step, detail })
        if step == ticket().step && detail == expected)
    );
    Ok(())
}

#[test]
fn scheduled_match_distinguishes_absence_from_disagreement() -> crate::test_assertions::TestResult {
    let mut tracker = ActionReplayTracker::new();
    let t = ticket();
    let out = SlotIdx::new(2);
    let abi = WorkflowDigest::from_bytes([3; 32]);
    tracker.require_failed_attempt_matches_schedule(t.action, t.step, 2)?;
    divergence(
        tracker.require_scheduled_ticket(t, out, abi),
        "action completion envelope missing schedule ticket",
    )?;
    tracker.mark_scheduled_ticket_effect(t, SlotIdx::new(1), out, abi)?;
    tracker.require_scheduled_ticket(t, out, abi)?;
    tracker.require_failed_attempt_matches_schedule(t.action, t.step, t.attempt)?;
    divergence(
        tracker.require_failed_attempt_matches_schedule(t.action, t.step, 2),
        "action failure attempt does not match schedule ticket",
    )?;
    reject_changed_fields(&tracker, t, out, abi)
}

fn reject_changed_fields(
    tracker: &ActionReplayTracker,
    t: ActionTicket,
    out: SlotIdx,
    abi: WorkflowDigest,
) -> crate::test_assertions::TestResult {
    for (offered, slot, digest) in [
        (
            ActionTicket {
                fencing_token: 1,
                ..t
            },
            out,
            abi,
        ),
        (t, SlotIdx::new(1), abi),
        (t, out, WorkflowDigest::from_bytes([4; 32])),
    ] {
        divergence(
            tracker.require_scheduled_ticket(offered, slot, digest),
            "action completion envelope does not match schedule ticket",
        )?;
    }
    Ok(())
}

#[test]
fn resolution_is_local_to_action_and_step() -> crate::test_assertions::TestResult {
    let mut tracker = ActionReplayTracker::new();
    let t = ticket();
    let other = StepIdx::new(4);
    tracker.mark_failed(t.action, other);
    tracker.mark_completed(ActionId::new(9), t.step);
    check_condition!(!tracker.is_resolved(t.action, t.step));
    check_condition!(tracker.is_resolved(t.action, other));
    check_condition!(tracker.is_resolved(ActionId::new(9), t.step));
    Ok(())
}
