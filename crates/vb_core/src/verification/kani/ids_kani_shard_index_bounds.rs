#![forbid(unsafe_code)]

use super::RunId;

#[kani::proof]
fn shard_index_bounded() {
    let run: u64 = kani::any();
    let shard_count: u64 = kani::any();
    let run_id = RunId::new(run);

    let result = run_id.shard_index(shard_count);

    if shard_count > 0 {
        kani::assert(
            result < shard_count,
            "shard_index must be strictly less than shard_count",
        );
    } else {
        kani::assert(result == 0, "shard_index must be 0 when shard_count == 0");
    }

    kani::cover!(run == 0 && shard_count == 1, "min key, 1 shard");
    kani::cover!(run == u64::MAX && shard_count == 1, "max key, 1 shard");
    kani::cover!(shard_count == 0, "zero shard_count reachable");
}

#[kani::proof]
fn shard_index_u64_max() {
    let run_id = RunId::new(u64::MAX);
    let shard_count: u64 = kani::any();

    let result = run_id.shard_index(shard_count);

    if shard_count > 0 {
        // shard_index_bounded proves the range separately for every run ID,
        // including MAX. Check the exact remainder here, not just its range.
        if let Some(expected) = u64::MAX.checked_rem(shard_count) {
            kani::assert(
                result == expected,
                "shard_index must equal u64::MAX % shard_count",
            );
        }
    } else {
        kani::assert(result == 0, "zero shard_count fallback is 0");
    }

    kani::cover!(shard_count == 1, "u64::MAX with 1 shard");
    kani::cover!(shard_count == 2, "u64::MAX with 2 shards");
    kani::cover!(shard_count == u64::MAX, "u64::MAX with max shard_count");
}

#[kani::proof]
fn shard_index_cover_boundaries() {
    let run: u64 = kani::any();
    let shard_count: u64 = kani::any();
    let run_id = RunId::new(run);

    let index = run_id.shard_index(shard_count);
    if shard_count <= 1 || run == 0 || run == shard_count {
        assert_eq!(index, 0);
    } else if run < shard_count {
        assert_eq!(index, run);
    }
    kani::cover!(run > 0 && run < shard_count, "nonzero first cycle");
    kani::cover!(run > 1 && run == shard_count, "first wrap");

    kani::cover!(run == 0, "run_id 0 reachable");
    kani::cover!(run == u64::MAX, "run_id u64::MAX reachable");
    kani::cover!(shard_count == 0, "shard_count 0 reachable");
    kani::cover!(shard_count == u64::MAX, "shard_count u64::MAX reachable");
}
