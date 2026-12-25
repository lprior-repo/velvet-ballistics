#[path = "../../crates/vb_runtime/src/recovery/full/parallel_ledger.rs"]
mod parallel_ledger;

use parallel_ledger::Lanes;
use vstd::prelude::*;

verus! {

spec fn change(lanes: Lanes) -> int {
    match lanes {
        Lanes::Keep => 0,
        Lanes::Open(count) => count as int,
        Lanes::Close(count) => -(count as int),
    }
}

spec fn total(history: Seq<Lanes>) -> int
    decreases history.len(),
{
    if history.len() == 0 { 0 } else { total(history.drop_last()) + change(history.last()) }
}

/// A recovered count is exactly the branches opened less the branches closed,
/// and a history that ever closes too many or opens too many is refused.
fn recover(history: &[Lanes]) -> (out: Option<u16>)
    ensures
        out matches Some(count) ==> count as int == total(history@),
        out.is_none() ==> exists|i: int| 0 < i <= history@.len()
            && !(0 <= #[trigger] total(history@.take(i)) <= u16::MAX),
{
    let mut current: u16 = 0;
    let mut i: usize = 0;
    proof { assert(history@.take(0) =~= Seq::empty()); }
    while i < history.len()
        invariant
            i <= history@.len(),
            current as int == total(history@.take(i as int)),
        decreases history@.len() - i,
    {
        proof {
            let next = history@.take(i as int + 1);
            assert(next.drop_last() =~= history@.take(i as int));
            assert(next.last() == history@[i as int]);
            assert(total(next) == current + change(history@[i as int]));
        }
        match parallel_ledger::after(current, history[i]) {
            Some(next) => { current = next; },
            None => {
                assert(!(0 <= total(history@.take(i as int + 1)) <= u16::MAX));
                return None;
            },
        }
        i += 1;
    }
    proof { assert(history@.take(i as int) =~= history@); }
    Some(current)
}

}
