#![forbid(unsafe_code)]

use proptest::prelude::*;

pub fn finite_f64_strategy() -> impl Strategy<Value = f64> {
    any::<f64>().prop_filter("must be finite (not NaN, not infinity)", |f| f.is_finite())
}

pub fn finite_f64_add_strategy() -> impl Strategy<Value = (f64, f64)> {
    finite_f64_strategy()
        .prop_flatten(|l| finite_f64_strategy().prop_map(move |r| (l, r)))
}

pub fn finite_f64_sub_strategy() -> impl Strategy<Value = (f64, f64)> {
    finite_f64_strategy()
        .prop_flatten(|l| finite_f64_strategy().prop_map(move |r| (l, r)))
}

pub fn finite_f64_mul_strategy() -> impl Strategy<Value = (f64, f64)> {
    finite_f64_strategy()
        .prop_flatten(|l| finite_f64_strategy().prop_map(move |r| (l, r)))
}

pub fn finite_f64_div_strategy() -> impl Strategy<Value = (f64, f64)> {
    finite_f64_strategy().prop_flatten(|l| {
        finite_f64_strategy()
            .prop_filter("divisor must be non-zero", |r| r != 0.0 && !r.is_nan())
            .prop_map(move |r| (l, r))
    })
}

pub fn nan_f64_strategy() -> impl Strategy<Value = f64> {
    any::<f64>().prop_filter("must be NaN", |f| f.is_nan())
}

pub fn infinite_f64_strategy() -> impl Strategy<Value = f64> {
    prop_oneof![Just(f64::INFINITY), Just(f64::NEG_INFINITY)]
}

pub fn f64_edge_case_strategy() -> impl Strategy<Value = f64> {
    prop_oneof![
        Just(f64::NAN),
        Just(f64::INFINITY),
        Just(f64::NEG_INFINITY),
        Just(f64::MIN_POSITIVE),
        Just(f64::MAX),
        Just(f64::MIN),
        Just(f64::from_bits(1_u64)),
        Just(f64::from_bits(0x000F_FFFF_FFFF_FFFF_u64)),
        Just(0.0_f64),
        Just(-0.0_f64),
    ]
}

pub fn subnormal_f64_strategy() -> impl Strategy<Value = f64> {
    prop_oneof![
        Just(f64::from_bits(1_u64)),
        Just(f64::from_bits(0x000F_FFFF_FFFF_FFFF_u64)),
        Just(f64::from_bits(0x8000_0000_0000_0001_u64)),
        Just(f64::from_bits(0x800F_FFFF_FFFF_FFFF_u64)),
    ]
}

pub fn f64_add_overflow_strategy() -> impl Strategy<Value = (f64, f64)> {
    prop_oneof![
        Just((f64::MAX / 2.0, f64::MAX / 2.0)),
        Just((f64::MAX / 2.0, f64::MAX / 2.0 + 1.0)),
        Just((f64::MAX, f64::MIN_POSITIVE)),
        Just((f64::MAX, f64::INFINITY)),
    ]
}

pub fn f64_sub_underflow_strategy() -> impl Strategy<Value = (f64, f64)> {
    prop_oneof![
        Just((1.0, 0.5 * f64::MIN_POSITIVE)),
        Just((f64::MIN_POSITIVE, f64::MIN_POSITIVE / 2.0)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finite_f64_strategy_always_produces_finite() {
        let mut runner = proptest::test_runner::TestRunner::default();
        runner
            .run(&finite_f64_strategy(), |f| {
                assert!(
                    f.is_finite(),
                    "finite_f64_strategy produced non-finite: {:?}",
                    f
                );
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn nan_f64_strategy_always_produces_nan() {
        let mut runner = proptest::test_runner::TestRunner::default();
        runner
            .run(&nan_f64_strategy(), |f| {
                assert!(f.is_nan(), "nan_f64_strategy produced non-NaN: {:?}", f);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn infinite_f64_strategy_always_produces_infinity() {
        let mut runner = proptest::test_runner::TestRunner::default();
        runner
            .run(&infinite_f64_strategy(), |f| {
                assert!(
                    f.is_infinite(),
                    "infinite_f64_strategy produced non-infinite: {:?}",
                    f
                );
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn f64_edge_case_strategy_covers_all_cases() {
        let mut runner = proptest::test_runner::TestRunner::default();
        runner
            .run(&f64_edge_case_strategy(), |f| {
                let special = f.is_nan()
                    || f.is_infinite()
                    || f.is_subnormal()
                    || f == 0.0
                    || f == -0.0
                    || f == f64::MIN_POSITIVE
                    || f == f64::MAX
                    || f == f64::MIN;
                assert!(special, "edge case strategy failed for: {:?}", f);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn finite_f64_div_strategy_never_generates_zero_divisor() {
        let mut runner = proptest::test_runner::TestRunner::default();
        runner
            .run(&finite_f64_div_strategy(), |(l, r)| {
                assert_ne!(r, 0.0, "divisor must not be zero");
                assert!(
                    r.is_finite(),
                    "divisor must be finite, got: {:?}",
                    r
                );
                assert!(
                    l.is_finite(),
                    "dividend must be finite, got: {:?}",
                    l
                );
                Ok(())
            })
            .unwrap();
    }
}
