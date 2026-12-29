#[path = "../src/shard/journal_ledger.rs"]
mod journal_ledger;

fn replay(held: u64, by: u64, budget: u64) {
    // Two u64 operands cannot saturate a u128. Narrow only after summing.
    let total = u128::from(held).saturating_add(u128::from(by));
    let next = journal_ledger::advance(held, by);
    assert_eq!(next, u64::try_from(total).ok(), "advance {held} by {by}");

    for bytes in [Some(held), next].into_iter().flatten() {
        assert_eq!(
            journal_ledger::over_budget(bytes, Some(budget)),
            budget.checked_sub(bytes).is_none(),
            "charge {bytes} against {budget}"
        );
        assert!(!journal_ledger::over_budget(bytes, None));
    }
}

#[test]
fn journal_ledger_distinguishes_overflow_from_budget_exhaustion() {
    const MAX: u64 = u64::MAX;
    replay(MAX - 1, 1, MAX); // exact fit
    replay(MAX - 1, 2, MAX); // overflow, not a saturated exact fit
    replay(0, 1, 0); // crosses the budget without overflow
    replay(MAX, 0, MAX - 1); // already over budget before a zero charge
}
