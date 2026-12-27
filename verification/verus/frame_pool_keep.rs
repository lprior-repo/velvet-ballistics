#[path = "../../crates/vb_runtime/src/frame_pool/keep.rs"]
mod keep;

use keep::Keep;
use vstd::prelude::*;

verus! {

// The other shapes in the order in which they are dropped, as free bytes each.
pub open spec fn total(shapes: Seq<u64>) -> nat
    decreases shapes.len(),
{
    if shapes.len() == 0 { 0 } else { total(shapes.drop_last()) + shapes.last() as nat }
}

// Release one frame. `own` bytes of its shape are free already. Dropping the
// other shapes one at a time always ends with the frame stored or dropped, and
// the free bytes of the shard stay within the limit.
pub fn release(others: &mut Vec<u64>, own: u64, idle: usize, max_idle: usize, frame: u64, limit: u64)
    -> (out: (bool, u64))
    requires
        total(old(others)@) + own <= limit,
    ensures
        total(final(others)@) + out.1 <= limit,
        out.1 == (if out.0 { own + frame } else { own as int }),
        !out.0 ==> idle >= max_idle || frame > limit || own + frame > limit,
{
    let mut pooled = sum(others, own, limit);
    loop
        invariant
            pooled == total(others@) + own,
            pooled <= limit,
        decreases others.len(),
    {
        match keep::on_release(idle, max_idle, pooled, frame, limit) {
            Keep::Store => { return (true, own + frame); },
            Keep::Drop => { return (false, own); },
            Keep::MakeRoom => {
                match others.pop() {
                    Some(bytes) => {
                        proof { reveal_with_fuel(total, 2); }
                        pooled = pooled - bytes;
                    },
                    None => { return (false, own); },
                }
            },
        }
    }
}

fn sum(shapes: &Vec<u64>, own: u64, limit: u64) -> (out: u64)
    requires total(shapes@) + own <= limit,
    ensures out == total(shapes@) + own,
{
    let mut out = own;
    let mut index = 0usize;
    while index < shapes.len()
        invariant
            index <= shapes.len(),
            total(shapes@) + own <= limit,
            out == total(shapes@.take(index as int)) + own,
        decreases shapes.len() - index,
    {
        proof {
            prefix(shapes@, index as int + 1);
            assert(shapes@.take(index as int + 1).drop_last() =~= shapes@.take(index as int));
        }
        out = out + shapes[index];
        index += 1;
    }
    assert(shapes@.take(index as int) =~= shapes@);
    out
}

proof fn prefix(shapes: Seq<u64>, n: int)
    requires 0 <= n <= shapes.len(),
    ensures total(shapes.take(n)) <= total(shapes),
    decreases shapes.len() - n,
{
    if n < shapes.len() {
        prefix(shapes, n + 1);
        assert(shapes.take(n + 1).drop_last() =~= shapes.take(n));
    } else {
        assert(shapes.take(n) =~= shapes);
    }
}

}
