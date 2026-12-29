//! Reduced witnesses for wrong endpoints, omitted reservations and narrowing.
//! Expected values use mathematical integers, independent of the checked operations.

use super::{boundary_range, history_room, pending_authority, retry, tick_rows};

#[test]
fn a_retry_must_be_issuable_and_recoverable() {
    for (recorded, ticket, cap, generation, expected) in [
        (1, 511, 512, 1, Some(512)),
        (5, 2, 5, 2, None),
        (1, 0, 5, 1, None),
        (1, 1, 5, 0, None),
    ] {
        let next = retry::next_attempt(recorded, ticket, cap)
            .filter(|&issued| pending_authority::permits(7, 7, 7, generation, issued, cap));
        assert_eq!(next, expected);
    }
}

#[test]
fn a_missing_row_is_not_row_zero_and_an_inverted_range_is_empty() {
    for (first, last, row, prior, refused) in [
        (1, 0, Some(1), false, true),
        (0, 0, Some(0), false, false),
        (1, 5, None, false, false),
        (4_294_967_296, 4_294_967_300, Some(0), false, true),
        (0, 0, None, true, true),
    ] {
        assert_eq!(boundary_range::blocked(prior, row, first, last), refused);
    }
}

#[test]
fn exhausting_the_history_counter_still_requires_ending_space() {
    assert!(!history_room::may_serve(u64::MAX, 0, 1, u64::MAX));
    assert!(history_room::may_serve(1, 1, 1, 3));
    assert!(!history_room::may_serve(0, 1, 1, 1));
}

#[test]
fn reserve_the_trailer_before_counting_complete_units() {
    for (capacity, room, trailer, width, expected) in [
        (3, 4, 2, 1, 2),
        (1, 5, 0, 2, 0),
        (1, 1, 2, 1, 0),
        (1, 1, 0, 0, 0),
        #[cfg(target_pointer_width = "64")]
        (4_294_967_296, 4_294_967_296, 0, 1, 4_294_967_296),
    ] {
        let limit = tick_rows::tick_row_limit(capacity, room, trailer);
        assert_eq!(tick_rows::units_within(limit, width), expected);
        if width != 0 {
            assert_eq!(tick_rows::may_start_step(0, limit, width), expected != 0);
        }
    }
}
