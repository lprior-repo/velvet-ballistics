#[path = "../src/recovery/full/action_failure_routing/recovery_handler_prefix.rs"]
mod recovery_handler_prefix;

use recovery_handler_prefix::{BeforeAsk, precedes_ask, restorable, ticket_fits};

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

#[test]
fn restoration_requires_a_matching_action_in_a_running_or_failed_run() {
    let action = u16::MAX;
    assert!(restorable(true, false, Some(action), action));
    assert!(restorable(false, true, Some(action), action));
    assert!(!restorable(false, false, Some(action), action));
    assert!(!restorable(true, false, None, action));
    assert!(!restorable(false, true, Some(action - 1), action));
}

#[test]
fn schedule_requires_both_ordered_slots_and_the_exact_failed_invocation() {
    let slots = (Some(0), Some(u16::MAX));
    let ticket = (3, 7);
    let fits = |pair, failure| ticket_fits(pair, 0, u16::MAX, ticket, failure);
    assert!(fits(slots, ticket));
    assert!(!fits((None, slots.1), ticket));
    assert!(!fits((slots.0, None), ticket));
    assert!(!fits((Some(1), slots.1), ticket));
    assert!(!fits((slots.0, Some(1)), ticket));
    assert!(!fits(slots, (4, 7)));
    assert!(!fits(slots, (3, 8)));
}

#[test]
fn other_events_only_precede_ask_when_they_keep_position() {
    let matches = |keeps| precedes_ask(1, Some(2), 3, 4, BeforeAsk::Other(keeps));
    assert!(matches(true));
    assert!(!matches(false));
}
