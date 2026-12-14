use proptest::prelude::*;

fn mode_active() -> bool {
    std::env::var("QUALITY_REPRO_MODE").as_deref() == Ok("recorded")
        && std::env::var_os("QUALITY_REPRO_REPLAY").is_some()
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 16,
        ..ProptestConfig::default()
    })]

    #[test]
    fn counterexample(x in 0u8..=255) {
        prop_assert!(
            !mode_active() || x < 100,
            "vb-yaml lib fixture counterexample {x}"
        );
    }
}