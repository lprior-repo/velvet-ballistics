#![forbid(unsafe_code)]

#[path = "../src/shard/generation_floor.rs"]
mod floor;

#[test]
fn private_retirement_preserves_shared_floor_even_at_the_limit() {
    assert!(!floor::still_counts(0, 0));
    let (own, shared) = floor::retire(Some(0), 0, u64::MAX);
    assert_eq!((own, shared), (Some(u64::MAX), 0));
    assert!(floor::still_counts(u64::MAX, shared));
    assert_eq!(floor::of_run(own, shared), u64::MAX);
    assert_eq!(floor::of_run(None, shared), 0);
}

#[test]
fn shadowed_private_floor_is_not_overwritten_by_the_effective_floor() {
    let (own, shared) = floor::retire(Some(5), 7, 1);
    assert_eq!((own, shared), (Some(5), 7));
    assert!(!floor::still_counts(5, shared));
    assert_eq!(floor::of_run(own, shared), 7);
}

#[test]
fn shared_retirement_neither_creates_a_private_floor_nor_regresses() {
    for (before, expected) in [(0, 1), (7, 7)] {
        let (own, shared) = floor::retire(None, before, 1);
        assert_eq!((own, shared), (None, expected));
        assert_eq!(floor::of_run(own, shared), expected);
    }
}
