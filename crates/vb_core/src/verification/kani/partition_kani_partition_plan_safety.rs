#![forbid(unsafe_code)]

use super::{
    KANI_MAX_SHARD_COUNT as MAX, KeyRange, PartitionConfig, PartitionError, PartitionPlan,
    ShardCount,
};

// Retain the repository's bounded 1..=32 shard domain and every u64 keyspace end.
// Construct the plan through production, including its inclusive-span arithmetic.
fn plan_for(n: usize, kmax: u64) -> Result<PartitionPlan, PartitionError> {
    let config = PartitionConfig::new(ShardCount::try_new(n)?, KeyRange::new(0, kmax)?);
    PartitionPlan::from_config(&config)
}

#[kani::proof]
// from_config emits at most 31 nonfinal ranges, then exits the loop.
#[kani::unwind(32)]
fn partition_plan_from_config_no_panic() {
    let n = 1 + kani::any::<usize>() % MAX;
    let kmax: u64 = kani::any();

    let result = plan_for(n, kmax);

    match result {
        Ok(plan) => kani::assert(
            plan.ranges.len() == n,
            "successful partition retains shard count",
        ),
        Err(PartitionError::ArithmeticOverflow { shard_index }) => kani::assert(
            usize::try_from(shard_index).is_ok_and(|index| index < n),
            "overflow belongs to a requested shard",
        ),
        Err(PartitionError::InvalidKeyRange { start, end }) => {
            kani::assert(start > end, "invalid range error retains reversed bounds")
        }
        Err(_) => kani::assert(
            false,
            "bounded nonzero shard count excludes configuration errors",
        ),
    }

    kani::cover!(n == 1, "single shard");
    kani::cover!(n == MAX, "max shards");
    kani::cover!(kmax == u64::MAX, "full keyspace");
    kani::cover!(kmax == 0, "singleton keyspace");
}

#[kani::proof]
// from_config emits at most 31 nonfinal ranges, then exits the loop.
#[kani::unwind(32)]
fn partition_plan_post_conditions() {
    let n = 1 + kani::any::<usize>() % MAX;
    let kmax: u64 = kani::any();

    let result = plan_for(n, kmax);

    match result {
        Ok(plan) => {
            let ranges = &plan.ranges;
            let len = plan.ranges.len();

            kani::assert(len == n, "plan length must equal n");
            kani::assert(len > 0, "plan must have at least one range");

            kani::assert(ranges[0].start() == 0, "first range must start at 0");

            kani::assert(ranges[len - 1].end() == kmax, "last range must end at kmax");

            for i in 0..len.saturating_sub(1) {
                let curr_end = ranges[i].end();
                let next_start = ranges[i + 1].start();
                match curr_end.checked_add(1) {
                    Some(expected) => {
                        kani::assert(expected == next_start, "ranges must be contiguous");
                    }
                    None => {
                        kani::assert(false, "end+1 overflow: no next range expected");
                    }
                }
            }

            // An arbitrary ordered pair checks all pairs without quadratic unrolling.
            let i: usize = kani::any();
            let j: usize = kani::any();
            if i < j && j < len {
                kani::assert(ranges[i].is_disjoint(ranges[j]), "ranges must be disjoint");
            }

            if len > 1 {
                kani::cover!(true, "multi-shard plan");
            }
        }
        Err(PartitionError::ArithmeticOverflow { shard_index }) => kani::assert(
            usize::try_from(shard_index).is_ok_and(|index| index < n),
            "overflow belongs to a requested shard",
        ),
        Err(PartitionError::InvalidKeyRange { start, end }) => {
            kani::assert(start > end, "invalid range error retains reversed bounds")
        }
        Err(_) => kani::assert(
            false,
            "bounded nonzero shard count excludes configuration errors",
        ),
    }

    kani::cover!(kmax == u64::MAX && n == MAX, "full keyspace, max shards");
}

#[kani::proof]
// from_config emits at most 31 nonfinal ranges, then exits the loop.
#[kani::unwind(32)]
fn partition_plan_covers_keyspace() {
    let n = 1 + kani::any::<usize>() % MAX;
    let kmax: u64 = kani::any();

    if let Ok(plan) = plan_for(n, kmax) {
        let len = plan.ranges.len();
        assert_eq!(len, n);
        assert_eq!(plan.ranges[0].start(), 0);
        assert_eq!(plan.ranges[len - 1].end(), kmax);
        if len > 0 {
            for i in 0..len.saturating_sub(1) {
                match plan.ranges[i].end().checked_add(1) {
                    Some(expected) => {
                        kani::assert(expected == plan.ranges[i + 1].start(), "no gaps");
                    }
                    None => panic!("nonfinal range exhausted the keyspace"),
                }
            }
        }
    }
}
