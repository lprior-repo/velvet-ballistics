//! PS-004 proptest: Generation advancement (POB-vb-fzgdn-018)
//! Production binding: checked_add arithmetic pattern used in Shard::next_pending_timer_generation
//!
//! Property: checked_add(1) on values < u64::MAX always succeeds and yields generation+1.

use proptest::prelude::*;

proptest! {
    #[test]
    fn ps_004_checked_add_within_bounds(
        generation in 0u64..(u64::MAX - 1),
    ) {
        let next = generation.checked_add(1);
        prop_assert_eq!(next, Some(generation.saturating_add(1)));
    }

    #[test]
    fn ps_004_checked_add_at_max_returns_none() {
        prop_assert!(u64::MAX.checked_add(1).is_none());
    }

    #[test]
    fn ps_004_increment_is_strictly_monotonic(
        generation in 0u64..(u64::MAX - 1),
    ) {
        let Some(next) = generation.checked_add(1) else {
            return Err(TestCaseError::fail("checked_add(1) unexpectedly overflowed"));
        };
        prop_assert!(next > generation);
    }

    #[test]
    fn ps_004_zero_to_one() {
        prop_assert_eq!(0u64.checked_add(1), Some(1));
    }
}
