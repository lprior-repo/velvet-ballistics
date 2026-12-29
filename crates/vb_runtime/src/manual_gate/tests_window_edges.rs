use crate::manual_gate::window::{Moment, moment};

#[test]
fn clock_ceiling_distinguishes_zero_width_from_overflow() -> proptest::test_runner::TestCaseResult {
    let end = u64::MAX;
    proptest::prop_assert_eq!(moment(end, 0, end - 1), Moment::BeforeOpen);
    proptest::prop_assert_eq!(moment(end, 0, end), Moment::InTime);
    proptest::prop_assert_eq!(moment(end, 1, 0), Moment::NoDeadline);
    proptest::prop_assert_eq!(moment(end - 2, 1, end), Moment::Late(end - 1));
    Ok(())
}
