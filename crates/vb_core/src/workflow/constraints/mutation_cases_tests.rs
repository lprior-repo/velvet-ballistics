use crate::workflow::{Bound, ExtraFields, Secretness};

#[test]
fn bound_accessors_return_stored_ends() {
    let bounded = Bound::new(Some(5), Some(9));
    assert_eq!(bounded.lower(), Some(5));
    assert_eq!(bounded.upper(), Some(9));
    let open_low = Bound::new(None, Some(-3));
    assert_eq!(open_low.lower(), None);
    assert_eq!(open_low.upper(), Some(-3));
    let open_high = Bound::new(Some(-7), None);
    assert_eq!(open_high.lower(), Some(-7));
    assert_eq!(open_high.upper(), None);
    assert_eq!(Bound::UNBOUNDED.lower(), None);
    assert_eq!(Bound::UNBOUNDED.upper(), None);
}

#[test]
fn bound_is_unbounded_requires_both_ends_none() {
    assert!(Bound::UNBOUNDED.is_unbounded());
    assert!(!Bound::new(Some(0), None).is_unbounded());
    assert!(!Bound::new(None, Some(0)).is_unbounded());
    assert!(!Bound::new(Some(0), Some(0)).is_unbounded());
}

#[test]
fn bound_contains_checks_both_ends() {
    let bounded = Bound::new(Some(2), Some(8));
    assert!(!bounded.contains(1));
    assert!(bounded.contains(2));
    assert!(bounded.contains(5));
    assert!(bounded.contains(8));
    assert!(!bounded.contains(9));
    assert!(Bound::UNBOUNDED.contains(i64::MIN));
    assert!(Bound::UNBOUNDED.contains(-5));
    assert!(Bound::UNBOUNDED.contains(i64::MAX));
    let low_only = Bound::new(Some(2), None);
    assert!(low_only.contains(2));
    assert!(!low_only.contains(1));
    let high_only = Bound::new(None, Some(8));
    assert!(high_only.contains(8));
    assert!(!high_only.contains(9));
}

#[test]
fn bound_inconsistency_flags_min_above_max() {
    assert!(Bound::new(Some(8), Some(2)).inconsistency());
    assert!(!Bound::new(Some(2), Some(8)).inconsistency());
    assert!(!Bound::new(Some(2), Some(2)).inconsistency());
    assert!(!Bound::new(Some(2), None).inconsistency());
    assert!(!Bound::new(None, Some(2)).inconsistency());
}

#[test]
fn extra_fields_predicates_match_variant() {
    assert!(ExtraFields::Allow.allows_extra());
    assert!(!ExtraFields::Allow.rejects_extra());
    assert_eq!(ExtraFields::Allow.as_option(), Some(true));
    assert!(!ExtraFields::Reject.allows_extra());
    assert!(ExtraFields::Reject.rejects_extra());
    assert_eq!(ExtraFields::Reject.as_option(), Some(false));
    assert!(!ExtraFields::Unspecified.allows_extra());
    assert!(!ExtraFields::Unspecified.rejects_extra());
    assert_eq!(ExtraFields::Unspecified.as_option(), None);
}

#[test]
fn secretness_predicates_match_variant() {
    assert!(Secretness::Secret.is_secret());
    assert!(!Secretness::NonSecret.is_secret());
    assert!(Secretness::Secret.as_bool());
    assert!(!Secretness::NonSecret.as_bool());
}
