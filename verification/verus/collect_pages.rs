#[path = "../../crates/vb_runtime/src/primitives/collect/page_kernel.rs"]
mod page_kernel;

use vstd::prelude::*;

verus! {

/// Every accepted prefix preserves the original source length and deadline.
fn resume_prefix(count: usize, limit: u64, observations: &Vec<(usize, u64)>) -> (n: usize)
    ensures
        n <= observations@.len(),
        forall|i: int| 0 <= i < n ==> (#[trigger] observations@[i]).0 == count && observations@[i].1 <= limit,
        n < observations@.len() ==> observations@[n as int].0 != count || observations@[n as int].1 > limit,
{
    let mut n = 0usize;
    while n < observations.len()
        invariant
            n <= observations@.len(),
            forall|i: int| 0 <= i < n ==> (#[trigger] observations@[i]).0 == count && observations@[i].1 <= limit,
        decreases observations.len() - n,
    {
        let (actual, elapsed) = observations[n];
        if !page_kernel::stable(actual, count) || !page_kernel::timely(elapsed, limit) {
            return n;
        }
        n += 1;
    }
    n
}

/// Collects a source page by page. The pages follow each other without a gap or
/// an overlap, reach the last item, and none is empty or longer than allowed.
fn collect(count: usize, size: usize, limit: usize) -> (out: Option<Vec<usize>>)

    ensures match out {
        Some(ends) => size > 0 && count <= limit && size <= limit && {
            let start = |k: int| if k == 0 { 0int } else { ends@[k - 1] as int };
            &&& start(ends@.len() as int) == count
            &&& forall|k: int| 0 <= k < ends@.len()
                ==> #[trigger] start(k) < ends@[k] && ends@[k] - start(k) <= size
        },
        None => size == 0 || count > limit || size > limit,
    },
{
    if !page_kernel::progresses(size) || !page_kernel::within(count, limit) || !page_kernel::within(size, limit) {
        return None;
    }
    let mut ends: Vec<usize> = Vec::new();
    let mut cursor: usize = 0;
    let ghost start = |ends: Seq<usize>, k: int| if k == 0 { 0int } else { ends[k - 1] as int };
    while !page_kernel::within(count, cursor)
        invariant
            size > 0, cursor <= count, start(ends@, ends@.len() as int) == cursor,
            start == |ends: Seq<usize>, k: int| if k == 0 { 0int } else { ends[k - 1] as int },
            forall|k: int| 0 <= k < ends@.len()
                ==> #[trigger] start(ends@, k) < ends@[k] && ends@[k] - start(ends@, k) <= size,
        decreases count - cursor,
    {
        let Some(end) = page_kernel::page_end(cursor, size, count) else {
            assert(false);
            return None;
        };
        assert(end > cursor);
        let ghost before = ends@;
        ends.push(end);
        proof {
            assert forall|k: int| 0 <= k < ends@.len() implies
                #[trigger] start(ends@, k) < ends@[k] && ends@[k] - start(ends@, k) <= size by {
                if k < before.len() {
                    assert(start(before, k) == start(ends@, k));
                }
            }
        }
        cursor = end;
    }
    proof {
        let own = |k: int| if k == 0 { 0int } else { ends@[k - 1] as int };
        assert forall|k: int| 0 <= k <= ends@.len() implies #[trigger] own(k) == start(ends@, k) by {}
    }
    Some(ends)
}

}
