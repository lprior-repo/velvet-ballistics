use super::super::budget::{after_work, take};

#[test]
fn take_preserves_rejected_and_empty_budgets_but_spends_at_limit() {
    let high = 1_u64 << 63;
    for (initial, limit, outcome, left) in [
        (high, high - 1, None, high),
        (0, 0, Some(false), 0),
        (3, 4, Some(true), 2),
        (u64::MAX, u64::MAX, Some(true), u64::MAX - 1),
    ] {
        let mut remaining = initial;
        let result = take(&mut remaining, limit);
        assert_eq!((result, remaining), (outcome, left), "{initial}/{limit}");
    }
}

#[test]
fn extra_work_charges_full_width_and_floors_at_zero() {
    assert_eq!(after_work(u64::MAX, 0), u64::MAX);
    assert_eq!(after_work(65_535, 65_534), 1);
    assert_eq!(after_work(u64::MAX, u64::MAX), 0);
    assert_eq!(after_work(1_u64 << 63, u64::MAX), 0);
}
