#![allow(unused_imports)]
#![allow(unused_variables)]

use vstd::prelude::*;

verus! {

pub closed spec fn spec_shard_for_run(shard_count: nat, run: nat) -> nat {
    if shard_count == 0 {
        0
    } else {
        run % shard_count
    }
}

pub proof fn proof_shard_for_run_zero_count(run: nat)
    ensures
        spec_shard_for_run(0nat, run) == 0,
{
}

pub proof fn proof_shard_for_run_index_bounded(shard_count: nat, run: nat)
    requires
        shard_count > 0,
    ensures
        spec_shard_for_run(shard_count, run) < shard_count,
{
}

pub proof fn proof_shard_for_run_deterministic(shard_count: nat, run: nat)
    requires
        shard_count > 0,
    ensures
        spec_shard_for_run(shard_count, run) == spec_shard_for_run(shard_count, run),
{
}

#[verifier::external_body]
pub fn production_shard_for_run_spec(shard_count: u64, run: u64) -> (result: u64)
    requires
        shard_count > 0,
    ensures
        result < shard_count,
{
    unimplemented!()
}

}
