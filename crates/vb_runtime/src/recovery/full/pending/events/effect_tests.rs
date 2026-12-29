use super::*;
use vb_core::{SeqNo, StepIdx, Taint};
use vb_storage::{DurableActionOutcome, EventSeq, JournalEvent as E};

#[test]
fn pending_effect_separates_resolution_scope_from_schedule_validation()
-> proptest::test_runner::TestCaseResult {
    let expected = RunId::new(u64::MAX);
    let entry = RecoveredPendingAction {
        step: StepIdx::ZERO,
        action: ActionId::new(u16::MAX),
    };
    let seq = EventSeq::new(3);
    for run in [RunId::new(0), expected] {
        for step in [entry.step, StepIdx::new(u16::MAX)] {
            for action in [entry.action, ActionId::new(0)] {
                let ticket = ActionTicket {
                    run,
                    step,
                    action,
                    seq: SeqNo::new(1),
                    run_attempt: 1,
                    attempt: 1,
                    capacity: 1,
                    fencing_token: 1,
                    idempotency_key: 1,
                };
                let output = SlotIdx::new(1);
                let action_abi_digest = WorkflowDigest::from_bytes([1; 32]);
                let schedule = E::ActionScheduledTicket {
                    run,
                    seq,
                    ticket,
                    input: SlotIdx::ZERO,
                    output,
                    action_abi_digest,
                };
                let same_key = step == entry.step && action == entry.action;
                // Even a foreign schedule with this key must reach validation, not disappear.
                proptest::prop_assert_eq!(
                    scheduled_ticket_event_for_entry(&entry, &schedule).is_some(),
                    same_key
                );
                for row in [
                    E::ActionFailedEvent {
                        run,
                        seq,
                        step,
                        action,
                        attempt: 1,
                    },
                    E::ActionCompletedEvent {
                        run,
                        seq,
                        step,
                        action,
                        attempt: 1,
                    },
                    E::ActionAbandoned { run, seq, ticket },
                    E::ActionCompletedEnvelope {
                        run,
                        seq,
                        ticket,
                        output,
                        outcome: DurableActionOutcome::Ready,
                        value: vec![],
                        encoded_len: 0,
                        taint: Taint::Clean,
                        value_digest: [0; 32],
                        action_abi_digest,
                    },
                    schedule,
                ] {
                    let resolved = matches!(
                        resolved_pending_action_effect(expected, &entry, &row),
                        PendingActionEventEffect::Resolved
                    );
                    proptest::prop_assert_eq!(
                        resolved,
                        same_key
                            && run == expected
                            && !matches!(row, E::ActionScheduledTicket { .. }),
                        "row {:?}",
                        row
                    );
                }
            }
        }
    }
    Ok(())
}
