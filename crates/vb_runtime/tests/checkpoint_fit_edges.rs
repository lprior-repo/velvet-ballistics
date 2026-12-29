#[path = "../src/runtime/checkpoint_startup/fit.rs"]
mod fit;

#[test]
fn adjacent_sequences_across_the_sign_bit_are_distinct() {
    let low = i64::MAX.unsigned_abs();
    let high = low + 1;
    assert!(fit::fits(true, high, high, high, true));
    assert!(!fit::fits(true, low, high, low, true));
    assert!(!fit::fits(true, low, low, high, true));
    assert!(!fit::fits(true, low, high, high, true));
}

#[cfg(target_pointer_width = "64")]
#[test]
fn prefix_cut_carries_across_word_and_sign_boundaries() {
    for len in [1_usize << 32, 1_usize << 63] {
        assert_eq!(fit::boundary(len - 1, len), Some(len));
        assert_eq!(fit::boundary(len, len), None);
        assert_eq!(fit::boundary(len, len - 1), None);
    }
}
