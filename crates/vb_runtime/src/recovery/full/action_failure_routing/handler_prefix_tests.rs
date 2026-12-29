use super::*;
use vb_core::RunId;

#[test]
fn ask_prefix_binds_the_wrapper_and_deadline_to_the_final_question() {
    let run = RunId::new(7);
    let handler = StepIdx::new(1);
    let step = StepIdx::new(2);
    let route = HandlerRoute {
        handler,
        handler_body: Some(step),
        error_slot: None,
    };
    let deadline = |step, seq| JournalEvent::SuspensionDeadlineEvent {
        run,
        step,
        seq: EventSeq::new(3),
        attempt: 1,
        schedule_seq: EventSeq::new(seq),
        deadline_unix_ms: 100,
    };
    let ask = JournalEvent::AskScheduledEvent {
        run,
        step,
        seq: EventSeq::new(4),
        attempt: 1,
    };
    let fits = |row| is_handler_ask_prefix(&[row, ask.clone()], route);
    assert!(fits(deadline(step, 4)));
    assert!(!fits(deadline(handler, 4)));
    assert!(!fits(deadline(step, 5)));
    let done = |step| JournalEvent::StepSucceeded {
        run,
        step,
        seq: EventSeq::new(3),
        output: SlotIdx::ZERO,
    };
    assert!(fits(done(handler)));
    assert!(!fits(done(step)));
    assert!(!is_handler_ask_prefix(&[done(handler)], route));
    assert!(!is_handler_ask_prefix(
        &[ask],
        HandlerRoute {
            handler_body: None,
            ..route
        }
    ));
}
