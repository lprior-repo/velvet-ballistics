use super::{shard_id_from_index, u32_to_f32_exact};
use proptest::prelude::*;

proptest! {
    #[test]
    fn a_shard_number_is_its_index(index: usize) {
        let number = u64::try_from(index)?.min(u64::from(u32::MAX));
        prop_assert_eq!(u64::from(shard_id_from_index(index)), number);
    }

    /// Up to 2^24 every number has its own float, and the bits are the ones the
    /// standard conversion gives. Above that the conversion cuts, never rounds up.
    #[test]
    fn a_count_is_shown_exactly(small in 0_u32..=16_777_216, large: u32) {
        prop_assert_eq!(f64::from(u32_to_f32_exact(small)), f64::from(small));
        let shown = f64::from(u32_to_f32_exact(large));
        prop_assert!(shown <= f64::from(large));
        prop_assert!(f64::from(large) - shown < 256.0);
    }
}
