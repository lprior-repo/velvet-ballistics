#![forbid(unsafe_code)]

pub(crate) fn home_index(hash: u64, shard_count: usize) -> usize {
    let Ok(count) = u64::try_from(shard_count) else {
        return 0;
    };
    let Some(remainder) = hash.checked_rem(count) else {
        return 0;
    };
    let Ok(index) = usize::try_from(remainder) else {
        return 0;
    };
    index
}

#[cfg(test)]
#[test]
fn home_handles_empty_and_non_power_of_two_counts() {
    assert_eq!(home_index(u64::MAX, 0), 0);
    assert_eq!(home_index(u64::MAX, 1), 0);
    assert_eq!(home_index(u64::MAX - 1, 3), 2);
    assert_eq!(home_index(4, 3), 1);
}

#[cfg(kani)]
#[kani::proof]
fn verify_home_index_bounds_and_remainder() {
    let count = usize::from(kani::any::<u8>() % 4) + 1;
    let id: u64 = kani::any();
    let index = home_index(id, count);
    assert!(index < count);
    assert_eq!(index as u64, id % count as u64);
    kani::cover!(count == 3 && index == 2, "non-power-of-two last shard");
}

#[cfg(kani)]
#[kani::proof]
fn verify_home_index_cycle() {
    let count = kani::any::<u8>() % 4 + 1;
    let id = u64::from(kani::any::<u32>());
    let next = id + u64::from(count);
    let shards = usize::from(count);
    assert_eq!(home_index(id, shards), home_index(next, shards));
    kani::cover!(count == 3 && id == 4, "one complete three-shard cycle");
}
