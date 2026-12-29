#![forbid(unsafe_code)]

#[path = "../src/batch/stage_guard.rs"]
mod stage_guard;
use stage_guard::{Growth, grow};

#[test]
fn maximum_byte_count_distinguishes_exact_fit_from_capped_refusal() {
    use Growth::{Fits, OverLimit, Overflow};
    const MAX: u64 = u64::MAX;

    // The same attempted count can mean an exact fit, a lowered limit,
    // or an unrepresentable sum. Removing the limit separates the latter two.
    for (row, limit, bounded, unbounded) in [
        (0, MAX, Fits(MAX), Fits(MAX)),
        (0, 0, OverLimit(MAX), Fits(MAX)),
        (1, 0, OverLimit(MAX), Overflow),
    ] {
        assert_eq!(
            grow(MAX, row, Some(limit)),
            bounded,
            "row={row} limit={limit}"
        );
        assert_eq!(grow(MAX, row, None), unbounded, "row={row}");
    }
}
