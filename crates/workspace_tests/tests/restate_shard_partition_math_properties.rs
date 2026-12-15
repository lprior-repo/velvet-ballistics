#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use proptest::prelude::*;
use proptest::test_runner::TestCaseError;
use vb_core::ids::RunId;
use vb_core::shard::partition::{
    KeyRange, MAX_SHARD_COUNT, PartitionConfig, PartitionError, PartitionPlan, ShardCount,
};

fn assert_ok<T, E: std::fmt::Debug>(
    result: Result<T, E>,
    context: &str,
) -> Result<T, TestCaseError> {
    match result {
        Ok(v) => Ok(v),
        Err(e) => Err(TestCaseError::fail(format!("{context}: {e:?}"))),
    }
}

fn any_u64() -> impl Strategy<Value = u64> {
    proptest::num::u64::ANY
}

fn key_range_strategy() -> impl Strategy<Value = KeyRange> {
    (any_u64(), any_u64()).prop_map(|(a, b)| {
        let (start, end) = if a <= b { (a, b) } else { (b, a) };
        match KeyRange::new(start, end) {
            Ok(kr) => kr,
            Err(_) => KeyRange::full_keyspace(),
        }
    })
}

fn shard_count_strategy() -> impl Strategy<Value = ShardCount> {
    (1usize..=MAX_SHARD_COUNT).prop_map(|n| ShardCount::try_new(n).unwrap_or_default())
}

fn partition_config_strategy() -> impl Strategy<Value = PartitionConfig> {
    (shard_count_strategy(), key_range_strategy()).prop_map(|(sc, kr)| PartitionConfig::new(sc, kr))
}

fn partition_plan_strategy() -> impl Strategy<Value = PartitionPlan> {
    partition_config_strategy().prop_filter_map("valid plan", |config| {
        PartitionPlan::from_config(&config).ok()
    })
}

proptest! {
    #[test]
    fn proptest_range_union_covers_keyspace(config in partition_config_strategy()) {
        let plan = assert_ok(PartitionPlan::from_config(&config), "from_config")?;
        let ranges = plan.ranges();
        let kmin = config.keyspace.start();
        let kmax = config.keyspace.end();

        assert_eq!(ranges.len(), config.shard_count.get());
        assert_eq!(ranges.first().ok_or_else(||TestCaseError::fail("missing partition"))?.start(), kmin);
        assert_eq!(ranges.last().ok_or_else(||TestCaseError::fail("missing partition"))?.end(), kmax);

        for i in 0..ranges.len().saturating_sub(1) {
            let next = ranges.get(i).ok_or_else(||TestCaseError::fail("missing partition"))?.end().checked_add(1);
            assert!(next.is_some(), "range end overflow");
            assert_eq!(next, Some(ranges.get(i.saturating_add(1)).ok_or_else(||TestCaseError::fail("missing partition"))?.start()), "gap at range {i}");
        }
    }
}

proptest! {
    #[test]
    fn proptest_ranges_intersections_empty(config in partition_config_strategy()) {
        let plan = assert_ok(PartitionPlan::from_config(&config), "from_config")?;
        let ranges = plan.ranges();
        for (left, right) in ranges.iter().zip(ranges.iter().skip(1)) {
            assert!(left.is_disjoint(*right), "adjacent ranges overlap");
            assert!(left.end() < right.start(), "ranges are not strictly ordered");
        }
    }
}

proptest! {
    #[test]
    fn proptest_ranges_contiguous(config in partition_config_strategy()) {
        let plan = assert_ok(PartitionPlan::from_config(&config), "from_config")?;
        let ranges = plan.ranges();
        assert_eq!(ranges.first().ok_or_else(||TestCaseError::fail("missing partition"))?.start(), config.keyspace.start());
        for i in 0..ranges.len().saturating_sub(1) {
            let next = ranges.get(i).ok_or_else(||TestCaseError::fail("missing partition"))?.end().checked_add(1);
            assert!(next.is_some(), "overflow");
            assert_eq!(next.unwrap_or(0), ranges.get(i.saturating_add(1)).ok_or_else(||TestCaseError::fail("missing partition"))?.start());
        }
        assert_eq!(ranges.last().ok_or_else(||TestCaseError::fail("missing partition"))?.end(), config.keyspace.end());
    }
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
    fn proptest_rejects_zero_shard_count(raw in proptest::num::usize::ANY) {
        let result = ShardCount::try_new(raw);
        if raw == 0 {
            assert!(matches!(result, Err(PartitionError::ZeroShardCount)));
        }
    }
}

proptest! {
    #[test]
    fn proptest_rejects_excessive_shard_count(raw in proptest::num::usize::ANY) {
        let result = ShardCount::try_new(raw);
        match raw {
            0 => assert!(matches!(result, Err(PartitionError::ZeroShardCount))),
            n if n > MAX_SHARD_COUNT => {
                assert!(matches!(result, Err(PartitionError::ShardCountExceedsMax { .. })));
            }
            _ => assert!(result.is_ok()),
        }
    }
}

proptest! {
    #[test]
    fn proptest_rejects_inverted_range(a in any_u64(), b in any_u64()) {
        let result = KeyRange::new(a, b);
        if a > b {
            assert!(matches!(result, Err(PartitionError::InvalidKeyRange { start, end })
                if start == a && end == b));
        } else {
            assert!(result.is_ok());
        }
    }
}

proptest! {
    #[test]
    fn proptest_key_to_shard_lookup(plan in partition_plan_strategy()) {
        let ranges = plan.ranges();
        for (idx, range) in ranges.iter().enumerate() {
            let mid = range.start().saturating_add(
                range.end().saturating_sub(range.start()) / 2
            );
            for key in [range.start(), mid, range.end()].iter() {
                if range.contains(*key) {
                    assert_eq!(plan.shard_for_key(*key), Some(idx));
                }
            }
        }
        let first = ranges.first().ok_or_else(||TestCaseError::fail("missing partition"))?.start();
        let last = ranges.last().ok_or_else(||TestCaseError::fail("missing partition"))?.end();
        if first > 0 {
            assert_eq!(plan.shard_for_key(first.saturating_sub(1)), None);
        }
        if last < u64::MAX {
            assert_eq!(plan.shard_for_key(last.saturating_add(1)), None);
        }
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
    fn proptest_shard_count_bounded(raw in 1usize..=MAX_SHARD_COUNT) {
        let sc = match ShardCount::try_new(raw) {
            Ok(s) => s,
            Err(_) => return Err(TestCaseError::fail("valid raw should produce ShardCount")),
        };
        assert!(sc.get() >= 1 && sc.get() <= MAX_SHARD_COUNT);
        let sc2 = sc;
        assert_eq!(sc2.get(), sc.get());
        let sc3 = sc;
        assert_eq!(sc3.get(), sc.get());
        assert_eq!(sc.as_u64(), u64::try_from(sc.get())?);
    }
}

#[test]
fn proptest_shard_count_default() {
    let sc = ShardCount::default();
    assert_eq!(sc.get(), 1);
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

proptest! {
    #[test]
    fn proptest_key_range_adjacent(
        a in key_range_strategy(),
        b in key_range_strategy(),
    ) {
        assert_eq!(a.is_adjacent_to(b), b.is_adjacent_to(a));

        let expected = a.end().checked_add(1) == Some(b.start())
            || b.end().checked_add(1) == Some(a.start());
        assert_eq!(a.is_adjacent_to(b), expected);

        if a.intersection(b).is_some() {
            assert!(!a.is_adjacent_to(b));
        }
    }
}

fn ok<T, E: std::fmt::Debug>(r: Result<T, E>, label: &str) -> T {
    match r {
        Ok(v) => v,
        Err(e) => {
            eprintln!("TEST FAILURE: {label}: {e:?}");
            std::process::abort();
        }
    }
}

#[test]
fn test_single_key_range() {
    let kr = ok(KeyRange::new(42, 42), "single key");
    assert!(kr.contains(42));
    assert!(!kr.contains(41));
    assert!(!kr.contains(43));
    assert!(kr.is_disjoint(ok(KeyRange::new(0, 41), "valid")));
    assert!(kr.is_adjacent_to(ok(KeyRange::new(43, 100), "valid")));
}

#[test]
fn test_max_key_final_shard() {
    let config = PartitionConfig::new(
        ok(ShardCount::try_new(4), "4"),
        ok(KeyRange::new(0, u64::MAX), "full"),
    );
    let plan = ok(PartitionPlan::from_config(&config), "valid config");

    assert!(
        plan.ranges()
            .last()
            .is_some_and(|range| range.contains(u64::MAX))
    );
}

#[test]
fn test_four_shards_contiguous() {
    let config = PartitionConfig::new(
        ok(ShardCount::try_new(4), "4"),
        ok(KeyRange::new(0, 99), "valid"),
    );
    let plan = ok(PartitionPlan::from_config(&config), "valid config");
    assert_eq!(plan.ranges().len(), 4);
    for (left, right) in plan.ranges().iter().zip(plan.ranges().iter().skip(1)) {
        let next = left.end().checked_add(1);
        assert!(next.is_some());
        assert_eq!(next.unwrap_or(0), right.start());
    }
}

#[test]
fn test_boundary_rejections() {
    assert!(matches!(
        ShardCount::try_new(0),
        Err(PartitionError::ZeroShardCount)
    ));
    assert!(matches!(
        ShardCount::try_new(MAX_SHARD_COUNT + 1),
        Err(PartitionError::ShardCountExceedsMax { .. })
    ));
    assert!(matches!(
        KeyRange::new(100, 50),
        Err(PartitionError::InvalidKeyRange { .. })
    ));
}

#[test]
fn test_partition_plan_single_shard() {
    let config = PartitionConfig::new(
        ok(ShardCount::try_new(1), "1"),
        ok(KeyRange::new(100, 200), "valid"),
    );
    let plan = ok(PartitionPlan::from_config(&config), "valid config");
    assert_eq!(plan.ranges().len(), 1);
    assert_eq!(plan.ranges().first().map(|r| r.start()), Some(100));
    assert_eq!(plan.ranges().first().map(|r| r.end()), Some(200));
    assert_eq!(plan.shard_for_key(150), Some(0));
    assert_eq!(plan.shard_for_key(50), None);
}

#[test]
fn test_partition_plan_invariants_suite() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let cases = [
        (1, 0, u64::MAX),
        (2, 0, u64::MAX),
        (3, 0, u64::MAX),
        (4, 0, u64::MAX),
        (7, 0, u64::MAX),
        (16, 0, u64::MAX),
        (32, 0, u64::MAX),
        (4, 100, 999),
        (5, 0, 99),
    ];
    for (n, kmin, kmax) in cases.iter() {
        let config = PartitionConfig::new(
            ok(ShardCount::try_new(*n), "valid n"),
            ok(KeyRange::new(*kmin, *kmax), "valid range"),
        );
        let plan = ok(PartitionPlan::from_config(&config), "valid config");
        let ranges = plan.ranges();
        try_assert_eq!(ranges.len(), *n)?;
        try_assert_eq!(ranges.first().ok_or("missing partition")?.start(), *kmin)?;
        try_assert_eq!(ranges.last().ok_or("missing partition")?.end(), *kmax)?;
        for i in 0..ranges.len().saturating_sub(1) {
            let next = ranges
                .get(i)
                .ok_or("missing partition")?
                .end()
                .checked_add(1);
            ensure!(next.is_some(), "overflow")?;
            try_assert_eq!(
                next.unwrap_or(0),
                ranges
                    .get(i.saturating_add(1))
                    .ok_or("missing partition")?
                    .start()
            )?;
        }
        for i in 0..ranges.len() {
            for j in (i + 1)..ranges.len() {
                ensure!(
                    ranges
                        .get(i)
                        .ok_or("missing partition")?
                        .is_disjoint(*ranges.get(j).ok_or("missing partition")?)
                )?;
            }
        }
    }

    Ok(())
}
