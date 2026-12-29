#[path = "../../crates/vb_runtime/src/runtime/checkpoint_startup/fit.rs"]
mod fit;

use vstd::prelude::*;

verus! {
fn accepted_cut(run: bool, key: u64, covered: u64, last: u64, digest: bool, index: usize, len: usize) -> (cut: Option<usize>)
    requires key as int == index as int,
    ensures
        cut.is_some() ==> run && digest && key == covered && covered == last && key < len,
        cut.is_some() ==> cut.unwrap() as int == key as int + 1 && cut.unwrap() <= len,
        run && digest && key == covered && key == last && key < len ==> cut.is_some(),
{
    if fit::fits(run, key, covered, last, digest) { fit::boundary(index, len) } else { None }
}
} // verus!
