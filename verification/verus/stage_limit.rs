#[path = "../../crates/vb_storage/src/stage_limit.rs"]
mod stage_limit;
use vstd::prelude::*;
verus! {
spec fn total(s: Seq<u64>) -> int
    decreases s.len(),
{
    if s.len() == 0 { 0 } else { total(s.drop_last()) + s.last() }
}

/// All or nothing: the visible length is zero on any refused prefix,
/// including overflow. Otherwise the exact mathematical total fits.
fn stage(charges: Vec<u64>, limit: u64) -> (n: usize)
    ensures n == 0 || (n == charges@.len() && total(charges@) <= limit),
        n < charges@.len() ==> exists|j: int| 0 < j <= charges@.len() && #[trigger] total(charges@.take(j)) > limit,
{
    let mut i = 0usize;
    let mut bytes = 0u64;
    assert(charges@.take(0).len() == 0);
    while i < charges.len()
        invariant i <= charges@.len(), bytes <= limit, bytes == total(charges@.take(i as int)),
        decreases charges@.len() - i,
    {
        let ghost next = charges@.take(i+1);
        assert(next.drop_last() =~= charges@.take(i as int));
        assert(next.last() == charges@[i as int]);
        assert(total(next) == bytes + charges@[i as int]);
        match stage_limit::accumulate(bytes, charges[i]) {
            Some(value) if stage_limit::within(value, limit) => { bytes = value; }
            _ => {
                assert(total(charges@.take(i+1)) > limit);
                return stage_limit::visible(true, i);
            }
        }
        i += 1;
    }
    assert(charges@.take(i as int) =~= charges@);
    stage_limit::visible(false, i)
}
}
