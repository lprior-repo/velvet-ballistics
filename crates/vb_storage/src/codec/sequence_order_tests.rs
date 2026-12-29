use super::{RowOrder, judge, one_number, successor};

#[test]
fn low_word_alias_cannot_hide_foreign_owner_or_sequence_gap() {
    let expected = u64::MAX;
    let row = u64::from(u32::MAX);
    // Envelope and event agree, but only the low half matches the key.
    assert!(!one_number(expected, row, row));
    assert_eq!(judge(true, expected, row), RowOrder::Gap);
    assert_eq!(judge(false, expected, row), RowOrder::WrongRun);
    assert_eq!(successor(expected), None);
}

#[test]
fn envelope_disagreement_is_independent_of_row_order() {
    let last = u64::MAX;
    assert!(!one_number(last, last - 1, last));
    assert_eq!(judge(true, last, last), RowOrder::InOrder);
    assert!(!one_number(1, 1, 2));
    assert_eq!(judge(true, 1, 2), RowOrder::Gap);
    assert!(!one_number(last - 1, last, last));
    assert_eq!(successor(last - 1), Some(last));
    assert!(one_number(last, last, last));
}
