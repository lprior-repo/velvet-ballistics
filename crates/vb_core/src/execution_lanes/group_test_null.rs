use super::support::*;

pub(super) fn null_wins_after_failure() -> crate::test_assertions::LaneTestResult {
    let mut g = group(GroupMode::FirstSuccess, 2, 2)?;
    let t0 = admit(&mut g)?;
    let t1 = admit(&mut g)?;
    complete(&mut g, t0, LaneCompletion::Failed)?;
    check_assert_eq!(g.outcome(), GroupOutcome::Pending);
    complete(&mut g, t1, success(SlotValue::Null, Taint::Secret))?;
    let winner = match g.outcome() {
        GroupOutcome::Winner(w) => w,
        _ => return Err(GroupError::InvalidTransition.into()),
    };
    check_assert_eq!(winner.token, t1);
    check_assert_eq!(winner.value, SlotValue::Null);
    check_assert_eq!(winner.taint, Taint::Secret);
    Ok(())
}
