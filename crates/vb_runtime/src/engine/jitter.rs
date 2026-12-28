#![forbid(unsafe_code)]

use rand::Rng;

#[must_use]
pub fn scale_random(random: u64, span: u64) -> u64 {
    if span == 0 {
        return 0;
    }
    let high = u128::from(random)
        .checked_mul(u128::from(span))
        .map_or(0, |product| product >> 64);
    u64::try_from(high).map_or(u64::MAX, |scaled| scaled)
}

pub fn jitter_delay(lower: u64, upper: u64, rng: &mut impl Rng) -> u64 {
    jitter_delay_from_random(lower, upper, rng.next_u64())
}

#[must_use]
pub fn jitter_delay_from_random(lower: u64, upper: u64, random: u64) -> u64 {
    let span = upper.saturating_sub(lower);
    if span == 0 {
        return lower;
    }
    lower.saturating_add(scale_random(random, span))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_random_zero_span_is_zero() {
        assert_eq!(scale_random(0, 0), 0);
        assert_eq!(scale_random(u64::MAX, 0), 0);
    }

    #[test]
    fn scale_random_stays_below_span() {
        assert_eq!(scale_random(0, 1_000), 0);
        assert!(scale_random(u64::MAX, 1_000) < 1_000);
        assert_eq!(scale_random(u64::MAX, 1_000), 999);
    }

    #[test]
    fn scale_random_uses_the_high_half_of_the_product() {
        let span = (1_u64 << 63) + 1;
        assert_eq!(scale_random(1, span), 0);
        assert_eq!(scale_random(u64::MAX, span), span - 1);
    }

    #[test]
    fn scale_random_near_full_width_fits_u64() {
        assert_eq!(scale_random(u64::MAX, u64::MAX), u64::MAX - 1);
    }

    #[test]
    fn jitter_delay_from_random_respects_bounds() {
        let cases = [
            (0_u64, 1_000_u64, 0_u64),
            (0, 1_000, u64::MAX),
            (500, 1_000, 0),
            (500, 1_000, u64::MAX),
            (7, 8, u64::MAX),
        ];
        for (lower, upper, random) in cases {
            let delay = jitter_delay_from_random(lower, upper, random);
            assert!(
                delay >= lower && delay < upper,
                "delay {delay} outside [{lower}, {upper})"
            );
        }
    }

    #[test]
    fn jitter_delay_from_random_empty_span_returns_lower() {
        assert_eq!(jitter_delay_from_random(250, 250, u64::MAX), 250);
        assert_eq!(jitter_delay_from_random(250, 100, u64::MAX), 250);
    }

    #[test]
    fn jitter_delay_from_random_single_value_span_is_empty() {
        assert_eq!(jitter_delay_from_random(0, 1, u64::MAX), 0);
        assert_eq!(jitter_delay_from_random(7, 8, 0), 7);
    }

    #[test]
    fn jitter_delay_has_no_modulo_skew() {
        let span = 3_u64 << 62;
        let third = 1_u64 << 62;
        let mut rng = rand::rng();
        let mut low_third = 0_u32;
        for _ in 0..4_096 {
            let delay = jitter_delay(0, span, &mut rng);
            assert!(delay < span);
            if delay < third {
                low_third = low_third.saturating_add(1);
            }
        }
        assert!(
            (1_200..=1_550).contains(&low_third),
            "lowest-third draws {low_third}/4096, distribution is skewed"
        );
    }

    #[test]
    fn jitter_delay_is_not_constant() {
        let mut rng = rand::rng();
        let values: Vec<u64> = (0..64).map(|_| jitter_delay(0, 1_000, &mut rng)).collect();
        let first = values.first().copied();
        assert!(
            values.iter().any(|value| Some(*value) != first),
            "every draw returned {first:?}"
        );
    }

    #[test]
    fn jitter_delay_draws_within_bounds() {
        let mut rng = rand::rng();
        let mut low_count = 0_u32;
        let mut high_count = 0_u32;
        for _ in 0..256 {
            let delay = jitter_delay(0, 100, &mut rng);
            assert!(delay < 100);
            if delay < 50 {
                low_count += 1;
            } else {
                high_count += 1;
            }
        }
        assert!(low_count > 0, "no draws below the midpoint");
        assert!(high_count > 0, "no draws above the midpoint");
    }
}

#[cfg(test)]
proptest::proptest! {
    #[test]
    fn jitter_fixed_point_oracle(lower: u64, upper: u64, random: u64) {
        let fraction = |width: u64| (u128::from(random) * u128::from(width)) / (1_u128 << 64);
        proptest::prop_assert_eq!(u128::from(scale_random(random, upper)), fraction(upper));
        let expected = u128::from(lower) + fraction(upper.max(lower) - lower);
        proptest::prop_assert_eq!(u128::from(jitter_delay_from_random(lower, upper, random)), expected);
    }
}
