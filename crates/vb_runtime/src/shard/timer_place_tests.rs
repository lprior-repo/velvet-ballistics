use super::{comes_before, places};

#[test]
fn deadline_precedes_id_and_equal_deadlines_use_strict_unsigned_ids() {
    let high = u64::MAX >> 1;
    for (deadline, other_deadline, id, other_id, earlier) in [
        (1, 2, 1, 0, true),
        (1, 1, 1, 1, false),
        (high, high, high - 1, u64::MAX, true),
        (u64::MAX, u64::MAX - 1, 1, 0, false),
    ] {
        assert_eq!(
            comes_before(deadline.cmp(&other_deadline), id, other_id),
            earlier
        );
        assert_eq!(
            comes_before(other_deadline.cmp(&deadline), other_id, id),
            !earlier && (deadline, id) != (other_deadline, other_id)
        );
    }
}

#[test]
fn new_timer_uses_last_representable_length_without_wrapping() {
    let last = usize::MAX - 1;
    assert_eq!(places(None, None, last), Some((last, last, usize::MAX)));
    assert_eq!(places(None, None, usize::MAX), None);
}
