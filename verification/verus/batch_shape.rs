#[path = "../../crates/vb_storage/src/queue/writer/group/batch_shape.rs"]
mod batch_shape;

use batch_shape::{Admission, Group};
use vstd::prelude::*;

verus! {

/// For every staged batch the only non-member is exactly where retained
/// inputs go. No input can be silently dropped by an empty batch.
fn stage(count: usize, inputs: bool) -> (out: Option<usize>)
    ensures
        (out is None) == (count == 0 && inputs),
        out is Some ==> out->Some_0 == (if count == 0 { 0usize } else { 1usize }),
{
    match batch_shape::admission(count == 0, inputs) {
        Admission::Invalid => return None,
        Admission::Empty => return Some(0),
        Admission::Validate => assert(inputs),
        Admission::Plain => assert(!inputs),
    }
    let mut i = 0usize;
    let mut heads = 0usize;
    while i < count
        invariant
            count > 0,
            i <= count,
            heads == (if i == 0 { 0usize } else { 1usize }),
        decreases count - i,
    {
        let group = batch_shape::group_at(i, count);
        let head = batch_shape::batch_head(i);
        assert(head == !(group is Member));
        if head {
            heads += 1;
        }
        i += 1;
    }
    Some(heads)
}

}
