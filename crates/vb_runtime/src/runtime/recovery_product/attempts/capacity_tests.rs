use super::recovery_pending_capacity::{Source, permits};

#[test]
fn pending_capacity_preserves_inline_and_default_contracts() {
    for capacity in 0..=u16::MAX {
        assert_eq!(permits(capacity, Source::Default), capacity == 1);
        // Compiled inline policies already have a typed maximum. This check
        // compares it as-is, without interpreting zero as a missing policy.
        assert!(permits(capacity, Source::Inline(capacity)));
        assert!(!permits(capacity, Source::Inline(capacity ^ 1)));
    }
}

#[test]
fn pending_capacity_matches_checked_slot_conversion_without_truncation() {
    let values = (0..=u16::MAX).map(i64::from).chain([
        i64::MIN,
        -65_535,
        -1,
        65_536,
        65_537,
        131_071,
        i64::MAX,
    ]);
    for value in values {
        let expected = u16::try_from(value).ok().filter(|v| *v > 0);
        for capacity in [0, 1, 2, u16::MAX, expected.unwrap_or_default()] {
            assert_eq!(
                permits(capacity, Source::Slot(value)),
                expected == Some(capacity),
                "slot={value} capacity={capacity}"
            );
        }
    }
}
