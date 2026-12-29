use super::{due, end};

#[test]
fn earlier_nonzero_fence_wins_even_when_the_cursor_is_exhausted() {
    // Neither monotone clamping nor resetting to zero respects this cut.
    assert_eq!(end(257, 1), 1);
    assert_eq!(end(u64::MAX, 255), 255);
    // A short final page starting off the page boundary ends at the fence.
    let through = end(10, 100);
    assert_eq!(through, 100);
    assert!(!due(10, 20, 5, true));
    assert!(!due(through, 20, 5, false));
    assert!(due(through, 20, 5, true));
}
