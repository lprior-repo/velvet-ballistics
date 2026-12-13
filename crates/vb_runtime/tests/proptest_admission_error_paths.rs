use proptest::prelude::*;
use vb_core::ids::RunId;

proptest! {
    #[test]
    fn proptest_runid_deterministic_and_distinct(
        raw1 in 0u64..,
        raw2 in 0u64..,
    ) {
        let run1 = RunId::new(raw1);
        let run2 = RunId::new(raw2);

        if raw1 == raw2 {
            prop_assert_eq!(run1, run2, "same raw must produce equal RunId");
        } else {
            prop_assert_ne!(run1, run2, "different raw must produce distinct RunId");
        }
    }

    #[test]
    fn proptest_runid_clone_eq(
        raw in 0u64..,
    ) {
        let run = RunId::new(raw);
        let cloned = run;
        prop_assert_eq!(run, cloned);
    }

    #[test]
    fn proptest_runid_raw_round_trip(
        raw in 0u64..,
    ) {
        let run = RunId::new(raw);
        prop_assert_eq!(run.get(), raw);
    }

    #[test]
    fn proptest_runid_total_construction(
        raw in 0u64..,
    ) {
        let _run = RunId::new(raw);
    }
}
