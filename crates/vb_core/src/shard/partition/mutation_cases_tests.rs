use super::plan::{PartitionConfig, PartitionPlan};
use super::{KeyRange, MAX_SHARD_COUNT, PartitionError, ShardCount};

fn kr(start: u64, end: u64) -> KeyRange {
    KeyRange { start, end }
}

fn plan3() -> PartitionPlan {
    PartitionPlan {
        ranges: Box::new([kr(0, 2), kr(3, 5), kr(6, 8)]),
    }
}

#[test]
fn contains_boundaries_kill_mutations() {
    let range = kr(10, 20);
    assert!(range.contains(10));
    assert!(range.contains(20));
    assert!(range.contains(15));
    assert!(!range.contains(9));
    assert!(!range.contains(21));
    let single = kr(5, 5);
    assert!(single.contains(5));
    assert!(!single.contains(4));
    assert!(!single.contains(6));
    let full = KeyRange::full_keyspace();
    assert!(full.contains(0));
    assert!(full.contains(u64::MAX));
}

#[test]
fn size_values_kill_return_mutations() {
    assert_eq!(kr(0, 100).size(), 100);
    assert_eq!(kr(5, 5).size(), 0);
    assert_eq!(kr(3, 7).size(), 4);
    assert_eq!(KeyRange::full_keyspace().size(), u64::MAX);
}

#[test]
fn count_values_kill_return_mutations() {
    assert_eq!(kr(10, 20).count(), Some(11));
    assert_eq!(kr(5, 5).count(), Some(1));
    assert_eq!(kr(0, u64::MAX).count(), None);
    assert_eq!(KeyRange::full_keyspace().count(), None);
}

#[test]
fn is_singleton_kills_mutations() {
    assert!(kr(5, 5).is_singleton());
    assert!(kr(0, 0).is_singleton());
    assert!(!kr(5, 6).is_singleton());
    assert!(!kr(0, 100).is_singleton());
}

#[test]
fn intersection_kills_mutations() {
    assert_eq!(kr(10, 20).intersection(kr(5, 15)), Some(kr(10, 15)));
    assert_eq!(kr(0, 4).intersection(kr(10, 20)), None);
    assert_eq!(kr(0, 100).intersection(kr(10, 20)), Some(kr(10, 20)));
    assert_eq!(kr(5, 10).intersection(kr(5, 20)), Some(kr(5, 10)));
    assert_eq!(kr(5, 10).intersection(kr(0, 5)), Some(kr(5, 5)));
    assert_eq!(kr(10, 20).intersection(kr(21, 30)), None);
}

#[test]
fn is_adjacent_to_kills_mutations() {
    assert!(kr(0, 4).is_adjacent_to(kr(5, 9)));
    assert!(kr(5, 9).is_adjacent_to(kr(0, 4)));
    assert!(!kr(0, 4).is_adjacent_to(kr(6, 9)));
    assert!(!kr(0, 4).is_adjacent_to(kr(4, 9)));
    assert!(!kr(u64::MAX, u64::MAX).is_adjacent_to(kr(0, 0)));
    assert!(!kr(0, 0).is_adjacent_to(kr(u64::MAX, u64::MAX)));
}

#[test]
fn shard_count_try_new_kills_mutations() {
    assert_eq!(ShardCount::try_new(0), Err(PartitionError::ZeroShardCount));
    assert_eq!(ShardCount::try_new(1), Ok(ShardCount(1)));
    assert_eq!(
        ShardCount::try_new(MAX_SHARD_COUNT),
        Ok(ShardCount(MAX_SHARD_COUNT))
    );
    assert_eq!(
        ShardCount::try_new(65_537),
        Err(PartitionError::ShardCountExceedsMax {
            requested: 65_537,
            maximum: 65_536,
        })
    );
    assert_eq!(
        ShardCount::try_new(usize::MAX),
        Err(PartitionError::ShardCountExceedsMax {
            requested: u64::MAX,
            maximum: 65_536,
        })
    );
}

#[test]
fn is_single_shard_kills_mutations() {
    assert!(ShardCount(1).is_single_shard());
    assert!(!ShardCount(2).is_single_shard());
    assert!(!ShardCount(0).is_single_shard());
    assert!(!ShardCount(MAX_SHARD_COUNT).is_single_shard());
}

#[test]
fn from_config_error_paths_kill_mutations() {
    let cfg = PartitionConfig::new(ShardCount(0), kr(0, 100));
    assert_eq!(
        PartitionPlan::from_config(&cfg),
        Err(PartitionError::ZeroShardCount)
    );

    let cfg = PartitionConfig::new(ShardCount(MAX_SHARD_COUNT), kr(0, 100));
    assert_eq!(
        PartitionPlan::from_config(&cfg),
        Err(PartitionError::ArithmeticOverflow { shard_index: 0 })
    );

    let cfg = PartitionConfig::new(ShardCount(2), kr(0, 0));
    assert_eq!(
        PartitionPlan::from_config(&cfg),
        Err(PartitionError::ArithmeticOverflow { shard_index: 0 })
    );

    let cfg = PartitionConfig::new(ShardCount(4), kr(0, 1));
    assert_eq!(
        PartitionPlan::from_config(&cfg),
        Err(PartitionError::ArithmeticOverflow { shard_index: 0 })
    );

    let cfg = PartitionConfig::new(ShardCount(2), kr(10, 5));
    assert_eq!(
        PartitionPlan::from_config(&cfg),
        Err(PartitionError::InvalidKeyRange { start: 10, end: 5 })
    );

    let cfg = PartitionConfig::new(ShardCount(65_537), kr(0, 100));
    assert_eq!(
        PartitionPlan::from_config(&cfg),
        Err(PartitionError::ShardCountExceedsMax {
            requested: 65_537,
            maximum: 65_536,
        })
    );
}

#[test]
fn partition_error_messages_name_each_failure() {
    assert_eq!(
        PartitionError::ZeroShardCount.to_string(),
        "shard count must be at least 1"
    );
    assert_eq!(
        PartitionError::ShardCountExceedsMax {
            requested: 2,
            maximum: 1
        }
        .to_string(),
        "shard count 2 exceeds maximum 1"
    );
    assert_eq!(
        PartitionError::InvalidKeyRange { start: 9, end: 3 }.to_string(),
        "invalid key range: start 9 > end 3"
    );
    assert_eq!(
        PartitionError::ArithmeticOverflow { shard_index: 4 }.to_string(),
        "arithmetic overflow at shard 4"
    );
}

#[test]
fn from_config_single_shard_kills_mutations() {
    let cfg = PartitionConfig::new(ShardCount(1), kr(5, 10));
    let expected = PartitionPlan {
        ranges: Box::new([kr(5, 10)]),
    };
    assert_eq!(PartitionPlan::from_config(&cfg), Ok(expected));

    let cfg = PartitionConfig::new(ShardCount(1), kr(0, 0));
    let expected = PartitionPlan {
        ranges: Box::new([kr(0, 0)]),
    };
    assert_eq!(PartitionPlan::from_config(&cfg), Ok(expected));
}

#[test]
fn from_config_even_and_uneven_distribution() {
    let cfg = PartitionConfig::new(ShardCount(3), kr(10, 12));
    let expected = PartitionPlan {
        ranges: Box::new([kr(10, 10), kr(11, 11), kr(12, 12)]),
    };
    assert_eq!(PartitionPlan::from_config(&cfg), Ok(expected));

    let cfg = PartitionConfig::new(ShardCount(4), kr(0, 10));
    let expected = PartitionPlan {
        ranges: Box::new([kr(0, 2), kr(3, 5), kr(6, 8), kr(9, 10)]),
    };
    assert_eq!(PartitionPlan::from_config(&cfg), Ok(expected));

    let cfg = PartitionConfig::new(ShardCount(2), kr(0, 1));
    let expected = PartitionPlan {
        ranges: Box::new([kr(0, 0), kr(1, 1)]),
    };
    assert_eq!(PartitionPlan::from_config(&cfg), Ok(expected));
}

#[test]
fn shard_for_key_boundaries_kill_mutations() {
    let plan = plan3();
    assert_eq!(plan.shard_for_key(0), Some(0));
    assert_eq!(plan.shard_for_key(1), Some(0));
    assert_eq!(plan.shard_for_key(2), Some(0));
    assert_eq!(plan.shard_for_key(3), Some(1));
    assert_eq!(plan.shard_for_key(4), Some(1));
    assert_eq!(plan.shard_for_key(5), Some(1));
    assert_eq!(plan.shard_for_key(6), Some(2));
    assert_eq!(plan.shard_for_key(7), Some(2));
    assert_eq!(plan.shard_for_key(8), Some(2));
    assert_eq!(plan.shard_for_key(9), None);
    assert_eq!(plan.shard_for_key(u64::MAX), None);
}

#[test]
fn shard_for_key_single_shard() {
    let plan = PartitionPlan {
        ranges: Box::new([kr(0, u64::MAX)]),
    };
    assert_eq!(plan.shard_for_key(0), Some(0));
    assert_eq!(plan.shard_for_key(u64::MAX), Some(0));
    assert_eq!(plan.shard_for_key(42), Some(0));
}

#[test]
fn validate_invariants_rejects_invalid_plans() {
    let empty = PartitionPlan {
        ranges: Box::new([]),
    };
    assert!(empty.validate_invariants().is_err());

    let inverted = PartitionPlan {
        ranges: Box::new([kr(10, 5)]),
    };
    assert!(inverted.validate_invariants().is_err());

    let non_contiguous = PartitionPlan {
        ranges: Box::new([kr(0, 2), kr(4, 6)]),
    };
    assert!(non_contiguous.validate_invariants().is_err());

    let overlapping = PartitionPlan {
        ranges: Box::new([kr(0, 3), kr(2, 5)]),
    };
    assert!(overlapping.validate_invariants().is_err());

    let valid = PartitionPlan {
        ranges: Box::new([kr(0, 2), kr(3, 5)]),
    };
    assert!(valid.validate_invariants().is_ok());

    let single = PartitionPlan {
        ranges: Box::new([kr(7, 7)]),
    };
    assert!(single.validate_invariants().is_ok());
}

#[test]
fn plan_accessors_kill_mutations() {
    let plan = plan3();
    assert_eq!(plan.shard_count(), 3);
    assert_eq!(plan.ranges().len(), 3);
    assert_eq!(plan.range_for(0), Some(&kr(0, 2)));
    assert_eq!(plan.range_for(1), Some(&kr(3, 5)));
    assert_eq!(plan.range_for(2), Some(&kr(6, 8)));
    assert_eq!(plan.range_for(3), None);
    assert_eq!(plan.ranges(), &[kr(0, 2), kr(3, 5), kr(6, 8)][..]);
}

#[test]
fn from_config_produces_valid_invariants() {
    let cfg = PartitionConfig::new(ShardCount(5), kr(100, 200));
    let result = PartitionPlan::from_config(&cfg);
    assert!(result.is_ok());
    if let Ok(plan) = result {
        assert!(plan.validate_invariants().is_ok());
        assert_eq!(plan.shard_count(), 5);
        assert_eq!(plan.range_for(0).map(|r| r.start()), Some(100));
        assert_eq!(plan.range_for(4).map(|r| r.end()), Some(200));
    }
}
