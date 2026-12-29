#[path = "../src/recovery/full/action_failure_routing/recovery_handler_prefix.rs"]
mod recovery_handler_prefix;

use recovery_handler_prefix::{BeforeAsk, precedes_ask};

#[test]
fn body_start_is_not_wrapper_success_or_another_questions_deadline() {
    let matches = |row| precedes_ask(u16::MAX, Some(1), 0, 0, row);
    assert!(matches(BeforeAsk::Started(1)));
    assert!(!matches(BeforeAsk::Succeeded(1)));
    assert!(!matches(BeforeAsk::Deadline(1, 0)));
    assert!(!precedes_ask(u16::MAX, None, 0, 0, BeforeAsk::Started(1)));
}

#[test]
fn coincident_steps_still_require_a_body_and_full_schedule_sequence() {
    let step = u16::MAX;
    let matches = |body, row| precedes_ask(step, body, step, u64::MAX, row);
    assert!(matches(None, BeforeAsk::Started(step)));
    assert!(!matches(None, BeforeAsk::Succeeded(step)));
    assert!(matches(Some(step), BeforeAsk::Succeeded(step)));
    assert!(matches(Some(step), BeforeAsk::Deadline(step, u64::MAX)));
    assert!(!matches(
        Some(step),
        BeforeAsk::Deadline(step, u64::MAX >> 1)
    ));
}
