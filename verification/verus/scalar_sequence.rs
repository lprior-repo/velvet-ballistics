#[path = "../../crates/vb_storage/src/recovery/complete_scalar/driver/events/row_sequence.rs"]
mod row_sequence;

use vstd::prelude::*;

verus! {

fn advance(previous: Option<u64>, same_run: bool, seq: u64) -> (position: Option<u64>)
    ensures
        !same_run ==> position == previous,
        previous == Some(u64::MAX) ==> position == previous,
        same_run && previous.is_none() ==> position == Some(seq),
        forall|n: u64| previous == Some(n) ==> (
            if same_run && seq as int == n as int + 1 {
                position == Some(seq)
            } else {
                position == previous
            }),
{
    if row_sequence::follows(same_run, previous, seq) { Some(seq) } else { previous }
}

} // verus!
