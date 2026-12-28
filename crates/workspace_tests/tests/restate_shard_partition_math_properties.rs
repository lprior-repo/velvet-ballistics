#![forbid(unsafe_code)]

use proptest::prelude::*;
use proptest::test_runner::TestCaseError;
use vb_core::ids::RunId;

const MAX_SHARD_COUNT: usize = 65_536;

fn any_u64() -> impl Strategy<Value = u64> {
    proptest::num::u64::ANY
}

proptest! {
    #[test]
    fn proptest_shard_index_bounded(
        run in any_u64(),
        shard_count in any_u64(),
    ) {
        let run_id = RunId::new(run);
        let result = run_id.shard_index(shard_count);
        if shard_count > 0 {
            assert!(result < shard_count);
        } else {
            assert_eq!(result, 0);
        }
    }

    #[test]
    fn proptest_shard_index_distribution(
        (run, sc) in (any_u64(), 1usize..=MAX_SHARD_COUNT),
    ) {
        let run_id = RunId::new(run);
        let sc = u64::try_from(sc)?; let result = run_id.shard_index(sc);
        assert!(result < sc);
    }
}

proptest! {
    #[test]
    fn proptest_shard_index_deterministic(
        run in any_u64(),
        shard_count in any_u64(),
    ) {
        let run_id = RunId::new(run);
        let r1 = run_id.shard_index(shard_count);
        let r2 = run_id.shard_index(shard_count);
        let r3 = run_id.shard_index(shard_count);
        assert_eq!(r1, r2);
        assert_eq!(r2, r3);
    }
}

proptest! {
    #[test]
    fn proptest_u64_max_key_routing(sc in 1usize..=MAX_SHARD_COUNT) {
        let run_id = RunId::new(u64::MAX);
        let sc = u64::try_from(sc)?; let result = run_id.shard_index(sc);
        assert!(result < sc);
        assert_eq!(result, u64::MAX.checked_rem(sc).ok_or_else(|| TestCaseError::fail("zero shard count"))?);
    }
}
