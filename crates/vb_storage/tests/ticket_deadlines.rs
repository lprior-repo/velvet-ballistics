#![forbid(unsafe_code)]

#[path = "../src/ticket_guard.rs"]
#[expect(dead_code, reason = "only the deadline guard is under test here")]
mod ticket_guard;

#[test]
fn timely_matches_the_open_closed_deadline_window() {
    const TOP: u64 = u64::MAX;
    for (scheduled, deadline, maximum) in [
        (TOP, 0, TOP),             // wrapping subtraction would manufacture a delay of one
        (TOP, TOP, TOP),           // no progress, even with the largest allowance
        (0, TOP, TOP),             // inclusive upper endpoint, full-width delay
        (1, TOP, TOP),             // the mathematical upper bound exceeds u64
        (0, 1, 0),                 // empty window
        (0, (1_u64 << 32) + 1, 1), // truncating the delay would admit it
    ] {
        // Sum in a wider domain, independently of the guard's checked subtraction.
        let upper = u128::from(scheduled) + u128::from(maximum);
        let expected = scheduled < deadline && u128::from(deadline) <= upper;
        assert_eq!(
            ticket_guard::timely(scheduled, deadline, maximum),
            expected,
            "scheduled={scheduled} deadline={deadline} maximum={maximum}"
        );
    }
}
