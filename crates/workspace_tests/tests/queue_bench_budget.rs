#[path = "../benches/velvet_ballistics/queue_timing.rs"]
mod queue_timing;

use queue_timing::{Timing, explicit_budget};
use std::time::Duration;

#[test]
fn only_explicit_queue_budgets_apply_and_zero_is_not_absent() {
    assert!(matches!(explicit_budget(None), Ok(None)));
    assert!(matches!(explicit_budget(Some("0")), Ok(Some(0))));
    assert!(matches!(explicit_budget(Some("101")), Ok(Some(101))));
    assert!(explicit_budget(Some("invalid")).is_err());
}

#[test]
fn queue_budget_compares_the_slowest_iteration_not_total_or_average() {
    let mut timing = Timing::default();
    for micros in [11, 101, 17] {
        timing.record(Duration::from_micros(micros));
    }
    assert_eq!(timing.total(), Duration::from_micros(129));
    assert_eq!(timing.maximum(), Duration::from_micros(101));
}
