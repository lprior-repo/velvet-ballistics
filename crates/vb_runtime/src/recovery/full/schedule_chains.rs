use super::schedule_kernel::{Row, after, still_counts};

fn scheduled(seq: u64, attempt: u16) -> Row {
    Row::Scheduled { seq, attempt }
}

#[test]
fn replacement_keeps_its_own_sequence_until_the_full_attempt_matches() {
    let first = after(None, scheduled(1, 1));
    let second = after(first, scheduled(2, 257));
    // Both attempts end in the same byte. The old resolution must not close the new wait.
    let pending = after(second, Row::Resolved { attempt: 1 });
    assert_eq!(pending, Some((2, 257)));
    assert_eq!(after(pending, Row::Resolved { attempt: 257 }), None);
}

#[test]
fn zero_replacement_discards_the_previous_schedule_before_resolution() {
    let first = after(None, scheduled(1, 1));
    assert_eq!(first, Some((1, 1)));
    let cleared = after(first, scheduled(u64::MAX, 0));
    assert_eq!(cleared, None);
    assert_eq!(after(cleared, Row::Resolved { attempt: 0 }), None);
}

#[test]
fn deadline_order_survives_replacement_across_the_sign_bit() {
    let seq = u64::MAX >> 1;
    let first = after(None, scheduled(seq - 1, u16::MAX));
    let next = after(first, scheduled(seq, u16::MAX - 1));
    assert_eq!(
        after(next, Row::Resolved { attempt: u16::MAX }),
        Some((seq, u16::MAX - 1))
    );
    assert!(!still_counts(seq - 1, seq));
    assert!(still_counts(seq, seq));
    assert!(still_counts(seq + 1, seq));
}
