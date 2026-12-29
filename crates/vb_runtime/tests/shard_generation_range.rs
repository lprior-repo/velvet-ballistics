#![forbid(unsafe_code)]

#[path = "../src/shard/generation_range.rs"]
mod generation_range;

use generation_range::of_shard;

#[test]
fn width_one_crosses_the_high_bit_without_rounding_up() {
    let half = 1_u64 << 63;
    assert_eq!(of_shard(half - 1, half), Some((half - 1, half)));
    // This kernel checks representability, not membership in a shard set.
    assert_eq!(of_shard(half, half), Some((half, half + 1)));
}

#[test]
fn zero_divisor_and_both_overflow_stages_reject() {
    assert_eq!(of_shard(0, 0), None);
    assert_eq!(of_shard(3, 2), None); // base overflows
    assert_eq!(of_shard(2, 2), None); // base fits, end overflows
}
