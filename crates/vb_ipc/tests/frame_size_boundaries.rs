#![forbid(unsafe_code)]

#[path = "../src/frame_size.rs"]
mod frame_size;

use frame_size::{admitted, complete, missing, total};

#[test]
fn exact_payload_can_still_overflow_the_whole_frame() {
    let max = usize::MAX;
    assert!(admitted(max, max) && complete(max, max));
    assert_eq!(total(1, max), None);
    // Shortening the payload by one byte reaches the last
    // representable goal. A complete payload alone still lacks that byte.
    assert_eq!(total(1, max - 1), Some(max));
    assert_eq!(missing(max - 1, max), 1);
    assert_eq!(missing(0, max), max);
}

#[test]
fn read_deficit_payload_equality_and_admission_are_distinct() {
    let payload = 255;
    let goal = total(0, payload);
    assert_eq!(goal.map(|n| missing(payload + 1, n)), Some(0));
    assert!(!complete(payload + 1, payload));
    assert!(complete(payload, payload));
    assert!(!admitted(payload, payload - 1));
    assert_eq!(total(255, payload).map(|n| missing(payload, n)), Some(255));
}
