#[path = "../src/runtime/retry_recovery/validation/timer_position.rs"]
mod timer_position;

#[test]
fn retry_position_requires_exact_sequence_and_full_attempt_width() {
    let place = (42, 3, 1);
    let max = u64::MAX;
    let high = u16::MAX;
    for (prior, seq, index, next) in [
        (0, 0, 0, 0),
        (0, 1, 0, 0),
        (1, 0, 0, 0),
        (0, max, 0, 0),
        (max, 0, 0, 0),
        (max, max, high, high),
        (max - 1, max, high, high),
        (u64::from(u32::MAX), 1 << 32, high, high),
        (0, 1, 0, 256),
        (max - 2, max - 1, high, high - 1),
    ] {
        let expected = i128::from(seq) - i128::from(prior) == 1 && index == next;
        assert_eq!(
            timer_position::bound(place, place, place, prior, seq, Some(index), next),
            expected,
            "prior={prior} seq={seq} index={index} next={next}"
        );
    }
}
