#[path = "../../crates/vb_core/src/ids/offset.rs"]
mod offset;

use vstd::prelude::*;

verus! {

/// Walks forward in `hops`. The walk either reaches the exact sum or stops, so
/// an index never wraps round to an earlier step or slot.
pub fn walk(start: u16, hops: &[u16]) -> (end: Option<u16>)
    ensures
        end matches Some(at) ==> at == start + total(hops@),
        end is None ==> start + total(hops@) > u16::MAX,
{
    let mut at = start;
    let mut i: usize = 0;
    while i < hops.len()
        invariant
            i <= hops@.len(),
            at == start + total(hops@.take(i as int)),
        decreases hops@.len() - i,
    {
        proof {
            assert(hops@.take(i + 1).drop_last() =~= hops@.take(i as int));
            total_grows(hops@, i + 1);
        }
        match offset::forward(at, hops[i]) {
            Some(next) => at = next,
            None => return None,
        }
        i += 1;
    }
    assert(hops@.take(i as int) =~= hops@);
    Some(at)
}

pub open spec fn total(hops: Seq<u16>) -> int
    decreases hops.len(),
{
    if hops.len() == 0 { 0 } else { total(hops.drop_last()) + hops.last() }
}

proof fn total_grows(hops: Seq<u16>, upto: int)
    requires 0 <= upto <= hops.len(),
    ensures total(hops.take(upto)) <= total(hops),
    decreases hops.len() - upto,
{
    if upto < hops.len() {
        assert(hops.take(upto + 1).drop_last() =~= hops.take(upto));
        total_grows(hops, upto + 1);
    } else {
        assert(hops.take(upto) =~= hops);
    }
}

}
