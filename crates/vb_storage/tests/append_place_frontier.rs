#![forbid(unsafe_code)]

#[path = "../src/journal/append_place.rs"]
mod append_place;
use append_place::{continues, has_room};

#[test]
fn snapshot_continuity_is_independent_of_retained_capacity() {
    // A zero-width window admits only positions strictly before its start.
    // At MAX, the exclusive upper bound can lie outside the counter's range.
    const MAX: u64 = u64::MAX;
    for (seq, snapshot, first, limit, contiguous, room) in [
        (0, 1, 1, 0, true, true),
        (1, 0, 1, 0, true, false),
        (255, 255, 255, 0, true, false),
        (10, 3, 20, 8, false, true),
        (MAX, 0, 0, MAX, false, false),
        (MAX, MAX - 1, MAX, 1, true, true),
    ] {
        assert_eq!(
            continues(seq, false, Some(snapshot)),
            contiguous,
            "seq={seq} snapshot={snapshot}"
        );
        assert_eq!(continues(seq, false, None), seq == 0, "seq={seq}");
        assert!(continues(seq, true, None), "seq={seq}");
        assert_eq!(
            has_room(seq, first, limit),
            room,
            "seq={seq} first={first} limit={limit}"
        );
    }
}
