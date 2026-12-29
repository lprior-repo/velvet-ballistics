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
    assert_eq!(home_index(18_446_744_073_709_551_614, 3), 2);
    assert_eq!(home_index(4, 3), 1);
}

#[cfg(kani)]
fn shard_count() -> u8 {
    match kani::any::<u8>() % 4 {
        0 => 1,
        1 => 2,
        2 => 3,
        _ => 4,
    }
}

#[cfg(kani)]
#[kani::proof]
fn verify_home_index_bounds_and_remainder() {
    let count = shard_count();
    let id: u64 = kani::any();
    let index = home_index(id, usize::from(count));
    assert!(index < usize::from(count));
    assert_eq!(u64::try_from(index), Ok(id % u64::from(count)));
    kani::cover!(count == 3 && index == 2, "non-power-of-two last shard");
}

#[cfg(kani)]
#[kani::proof]
fn verify_home_index_cycle() {
    let count = shard_count();
    let id = u64::from(kani::any::<u32>());
    let Some(next) = id.checked_add(u64::from(count)) else {
        panic!("u32 run plus at most four shards must fit u64");
    };
    let shards = usize::from(count);
    assert_eq!(home_index(id, shards), home_index(next, shards));
    kani::cover!(count == 3 && id == 4, "one complete three-shard cycle");
}
