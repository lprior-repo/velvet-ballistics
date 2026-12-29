use super::*;
use vb_core::{ActionId, ActionTicket, RunId, SeqNo, SlotIdx, WorkflowDigest};
use vb_storage::EventSeq;

fn check(boundary: RecoveredRunBoundary, step: StepIdx, expected: [bool; 4]) {
    let actual = [
        boundary.is_open_ask_step(step),
        boundary.is_open_wait_event_step(step),
        boundary.is_waiting_timer_step(step),
        boundary.is_timed_ask_step(step),
    ];
    assert_eq!(actual, expected, "{:?} at {step:?}", boundary.kind());
}

#[test]
fn pauses_require_both_the_same_kind_and_step() {
    use RecoveredRunBoundary as B;
    for raw in [0, 1, u16::MAX] {
        let step = StepIdx::new(raw);
        let ask = RecoveredOpenAsk::new(step, EventSeq::ZERO);
        let event = RecoveredOpenWaitEvent::new(step);
        for deadline in [None, Some(0), Some(u64::MAX)] {
            let timer = RecoveredTimerSuspension::new(step, EventSeq::ZERO, deadline);
            let cases = [
                (B::from_open_ask(ask), [true, false, false, false]),
                (B::from_open_wait_event(event), [false, true, false, false]),
                (B::from_waiting_timer(timer), [false, false, true, false]),
                (B::from_timed_ask(timer), [false, false, false, true]),
            ];
            for (boundary, expected) in cases {
                check(boundary, step, expected);
                check(boundary, StepIdx::new(!raw), [false; 4]);
            }
        }
    }
}

#[test]
fn missing_action_and_retry_boundaries_are_not_pauses() {
    use RecoveredRunBoundary as B;
    let step = StepIdx::new(3);
    let ticket = ActionTicket {
        run: RunId::new(1),
        step,
        seq: SeqNo::new(1),
        action: ActionId::new(0),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: 1,
        capacity: 1,
        fencing_token: 1,
    };
    let action = RecoveredPendingActionTicket::new(
        EventSeq::ZERO,
        ticket,
        SlotIdx::ZERO,
        SlotIdx::new(1),
        WorkflowDigest::from_bytes([1; 32]),
    );
    let retry = RecoveredRetryTimer {
        step,
        generation: 1,
        deadline_unix_ms: 1,
        delay_ms: 1,
        failed_ticket: ticket,
    };
    check(B::none(), step, [false; 4]);
    check(B::from_pending_action(action), step, [false; 4]);
    check(B::from_retry_timer(retry), step, [false; 4]);
}
