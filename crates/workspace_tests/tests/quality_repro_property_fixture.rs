#![forbid(unsafe_code)]

fn mode_active() -> bool {
    std::env::var("QUALITY_REPRO_MODE").as_deref() == Ok("recorded")
        && std::env::var_os("QUALITY_REPRO_REPLAY").is_some()
}

mod replayed {
    use super::mode_active;
    use proptest::prelude::*;

    proptest! {
        #![proptest_config(ProptestConfig {
            cases: 16,
            ..ProptestConfig::default()
        })]

        #[test]
        fn counterexample(x in 0u8..=255) {
            prop_assert!(
                !mode_active() || !(100..=150).contains(&x),
                "quality-repro fixture counterexample {x}"
            );
        }
    }
}

mod plain {
    use super::mode_active;
    use proptest::prelude::*;

    proptest! {
        #![proptest_config(ProptestConfig {
            cases: 16,
            ..ProptestConfig::default()
        })]

        #[test]
        fn bounded(x in 0u8..=255) {
            prop_assert!(
                !mode_active() || x < 100,
                "plain bounded counterexample {x}"
            );
        }
    }
}

#[test]
fn sibling_signature_decoy() {
    assert!(
        !mode_active(),
        "quality-repro fixture counterexample 100"
    );
}

mod incidental {
    use super::mode_active;
    use proptest::prelude::*;

    proptest! {
        #![proptest_config(ProptestConfig {
            cases: 16,
            ..ProptestConfig::default()
        })]

        #[test]
        fn signature_in_stdout(x in 0u8..=255) {
            println!("quality-repro fixture counterexample 100");
            prop_assert!(
                !mode_active() || x < 100,
                "incidental decoy counterexample {x}"
            );
        }
    }
}

mod passing {
    use proptest::prelude::*;

    proptest! {
        #![proptest_config(ProptestConfig {
            cases: 16,
            ..ProptestConfig::default()
        })]

        #[test]
        fn always(x in 0u8..=255) {
            prop_assert!(
                x.checked_add(1).is_some() || x == u8::MAX,
                "passing {x}"
            );
        }
    }
}

mod collision {
    use super::mode_active;
    use proptest::prelude::*;

    proptest! {
        #![proptest_config(ProptestConfig {
            cases: 16,
            ..ProptestConfig::default()
        })]

        #[test]
        fn double(x in 0u8..=255) {
            prop_assert!(
                !mode_active() || x < 100,
                "collision double {x}"
            );
        }
    }
}

use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 16,
        ..ProptestConfig::default()
    })]

    #[test]
    fn collision__double(x in 0u8..=255) {
        prop_assert!(
            !mode_active() || x < 100,
            "collision double {x}"
        );
    }
}